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

use core::ffi::c_void;
use core::sync::atomic::{AtomicI32, Ordering};
use ee_render::gfx::input_views::MouseSignals;
use std::sync::Arc;

#[cfg(test)]
use ee_base::math::types::Ge2DPoint;
use ee_base::math::types::GeRectangle;
use ee_render::dx7::api::SurfaceDescription;
use ee_render::gfx::mouse_frame::EeGfxMouseFrame;
use ee_render::renderer::texture_files::{with_pack, TexturePack};

use crate::rts::EeCxxTsSection;

/// The frame and its locks belong to the game. Cursor state is shared with the renderer.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeRtsMouseFields {
    /// the desktop's height (unsigned: Update divides by it)
    pub mDesktopHeight: u32,
    pub mDesktopWidth: u32,
    pub signals: Arc<MouseSignals>,
    pub mBA2: bool,
    /// the frame's state (ee_render gfx mouse_frame.rs: the drawn position, the save-under records, the pointer
    /// pictures, the in-frame and just-loaded flags)
    pub mFrame: Box<EeGfxMouseFrame>,
    /// (named by the ctor's asserts)
    pub mRenderLock: *mut EeCxxTsSection,
    pub mInputLock: *mut EeCxxTsSection,
}

impl Default for EeRtsMouseFields {
    fn default() -> Self {
        Self {
            mDesktopHeight: 0,
            mDesktopWidth: 0,
            signals: Default::default(),
            mBA2: false,
            mFrame: Box::default(),
            mRenderLock: core::ptr::null_mut(),
            mInputLock: core::ptr::null_mut(),
        }
    }
}

/// The same `GEVideoMode` record used by the game's display enumeration.
pub use crate::gamecpp::utilities::EeGamecppVideoMode as EeRtsVideoMode;

#[cfg(test)]
impl ee_base::shim::ShimFromFake for EeRtsVideoMode {
    fn from_fake(_: i64) -> Self {
        Self::default()
    }
}

/// A single decoded PNG size or the original file error.
pub struct PointerDimensions(pub Result<[u32; 2], i32>);

#[cfg(test)]
impl ee_base::shim::ShimFromFake for PointerDimensions {
    fn from_fake(v: i64) -> Self {
        // Fake pointer images are square. A nonpositive answer indicates a read failure.
        Self(if v > 0 { Ok([v as u32; 2]) } else { Err(FAILED) })
    }
}

/// A file returned by a texture path. Both disk and archive members must be
/// released through the file system, including when image decoding fails.
pub struct TextureFile {
    owner: crate::gamecpp::OwnedPtr,
}

#[cfg(not(test))]
impl TextureFile {
    pub(super) fn with_file<R>(&self, read: impl FnOnce(&mut ee_base::fs::CppFile) -> R) -> R {
        read(&mut ee_base::fs::CppFile(self.owner.0 as *mut _))
    }
}

impl core::fmt::Debug for TextureFile {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("TextureFile").field(&self.owner.0).finish()
    }
}

#[cfg(test)]
impl ee_base::shim::ShimArg for &TextureFile {}

pub struct TextureLookup(pub Result<TextureFile, i32>);

impl TextureLookup {
    pub(super) fn from_spec(status: i32, owner: crate::gamecpp::OwnedPtr) -> Self {
        Self(if status != OK {
            Err(status)
        } else if owner.0 == 0 {
            Err(NOT_FOUND)
        } else {
            Ok(TextureFile { owner })
        })
    }
}

#[cfg(test)]
impl ee_base::shim::ShimFromFake for TextureLookup {
    fn from_fake(v: i64) -> Self {
        let handle = v.max(0) as usize;
        let status = if v < 0 { v.unsigned_abs() as i32 } else { OK };
        Self::from_spec(status, crate::gamecpp::OwnedPtr::new(handle, |_| {}))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MouseSurface(pub SurfaceDescription);

#[cfg(test)]
impl ee_base::shim::ShimArg for MouseSurface {}

/// One reference returned by the screen, including a partial allocation
/// on failure. Installing into the frame transfers that reference and
/// releases the previous slot only after the new pointer is visible.
pub struct CreatedSurface {
    status: i32,
    surface: *mut c_void,
    release: fn(*mut c_void),
}

impl CreatedSurface {
    pub(super) fn new(status: i32, surface: *mut c_void) -> Self {
        let status = if status == OK && surface.is_null() { FAILED } else { status };
        #[cfg(not(test))]
        let release = super::ge_direct::surface_release;
        #[cfg(test)]
        let release = |_: *mut c_void| {};
        Self { status, surface, release }
    }

    fn install(mut self, slot: &mut *mut c_void) {
        std::mem::swap(slot, &mut self.surface);
    }
}

impl Drop for CreatedSurface {
    fn drop(&mut self) {
        if !self.surface.is_null() {
            (self.release)(self.surface);
        }
    }
}

#[cfg(test)]
impl ee_base::shim::ShimFromFake for CreatedSurface {
    fn from_fake(v: i64) -> Self {
        Self::new(v as i32, if v == 0 { core::ptr::dangling_mut() } else { core::ptr::null_mut() })
    }
}

ee_base::cpp_shims! {
    trait MouseCpp;
    fn fields(mouse: usize) -> *mut EeRtsMouseFields = crate::rts::ge_direct::mouse_fields;
    fn debug_out_long(format: &core::ffi::CStr, value: i32) = crate::rts::ge_direct::debug_out_long;
    fn screen_mode(screen: usize) -> EeRtsVideoMode = crate::rts::ge_direct::screen_mode;
    fn screen_create_surface(screen: usize, request: MouseSurface) -> CreatedSurface = crate::rts::ge_direct::mouse_surface;
    fn find_file(screen: usize, name: &core::ffi::CStr) -> TextureLookup = crate::rts::ge_direct::find_file;
    fn file_open_read(file: &TextureFile) -> i32 = crate::rts::ge_direct::file_open_read;
    fn file_png_dimensions(file: &TextureFile) -> PointerDimensions = crate::rts::ge_direct::file_png_dimensions;
    fn file_rewind(file: &TextureFile) -> i32 = crate::rts::ge_direct::file_rewind;
    fn file_close(file: &TextureFile) -> i32 = crate::rts::ge_direct::file_close;
    fn surf_load_png(surface: usize, file: &TextureFile) -> i32 = crate::rts::ge_direct::surf_load_png;
    fn surf_logical_shift(surface: usize) -> u32 = crate::rts::ge_direct::surf_logical_shift;
    fn surf_set_logical_shift(surface: usize, shift: u32) = crate::rts::ge_direct::surf_set_logical_shift;
    fn surf_set_transparency(surface: usize) = crate::rts::ge_direct::surf_set_transparency;
    fn surf_width(surface: usize) -> u32 = crate::rts::ge_direct::surf_width;
    fn surf_height(surface: usize) -> u32 = crate::rts::ge_direct::surf_height;
    fn surf_pixel_width(surface: usize) -> u32 = crate::rts::ge_direct::surf_pixel_width;
    fn surf_pixel_height(surface: usize) -> u32 = crate::rts::ge_direct::surf_pixel_height;
    fn surf_dereference(surface: *mut c_void) = crate::rts::ge_direct::surface_release;
    fn surf_copy(from: usize, to: usize, source: GeRectangle, destination: GeRectangle) -> i32 = crate::rts::ge_direct::surf_copy;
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

/// The smallest moves seen (`sMinXValue`, `sMinYValue`: 100 at the start).
static MIN_X: AtomicI32 = AtomicI32::new(100);
static MIN_Y: AtomicI32 = AtomicI32::new(100);

/// The pointer's description: `kind`, the screen mode's format and depth, 32x32.
fn description(mode: &EeRtsVideoMode, volatility: u32, transparent: bool) -> SurfaceDescription {
    SurfaceDescription {
        mType: SURFACE_OFFSCREEN,
        mPixelFormat: mode.pixel_format,
        mSurfaceVolatility: volatility,
        mWidth: 0x20,
        mHeight: 0x20,
        m14: 0,
        mMipLevelCount: 0,
        mPixelDepth: mode.bit_count,
        mIs3DRenderable: false,
        mIsTransparencyEnabled: transparent,
        mNoAlpha: false,
    }
}

fn texture_pack_log() -> bool {
    std::env::var_os("EE_TEXTURE_PACK_LOG").is_some_and(|v| !v.is_empty())
}

fn mf<'a, C: MouseCpp>(c: &mut C, mouse: usize) -> &'a mut EeRtsMouseFields {
    crate::gamecpp::records::at_head_mut(c.fields(mouse) as usize, 0)
}

/// Initialize the cursor before sharing it with the renderer.
pub(crate) fn initial_fields((width, height): (i32, i32)) -> EeRtsMouseFields {
    EeRtsMouseFields {
        signals: Arc::new(MouseSignals::new(8, 1.0)),
        mDesktopHeight: height as u32,
        mDesktopWidth: width as u32,
        ..Default::default()
    }
}

/// Snapshot the path and both scale settings under the same texture-pack lock.
/// The original 1,024-byte name buffer reserved its last byte for the NUL.
fn pointer_pack(pack: &TexturePack, file: &core::ffi::CStr) -> Option<(std::ffi::CString, i32, i32)> {
    let shift = pack.logical_shift();
    if shift <= 0 {
        return None;
    }
    let mut path = pack.enabled_pack_name(file.to_bytes())?;
    path.truncate(1023);
    Some((std::ffi::CString::new(path).ok()?, shift, pack.mip_levels_to_drop))
}

/// Leave the file ready for loading only after the header was decoded.
/// The caller still closes the file on every path.
fn read_pointer_size<C: MouseCpp>(c: &mut C, file: &TextureFile) -> (i32, [u32; 2]) {
    let opened = c.file_open_read(file);
    if opened != OK {
        return (opened, [0; 2]);
    }
    match c.file_png_dimensions(file).0 {
        Ok(size) => (c.file_rewind(file), size),
        Err(error) => (error, [0; 2]),
    }
}

/// `LoadPackPointer` (port): the texture pack's picture for `file` when the pack has one (its file is 32x32 << the
/// pack's scale; held at its pixel size, halved for the pack's extra MIP drop, with 32x32 as its logical size), in
/// `*slot` (the old one dereferenced); an error, and the slot untouched, otherwise.
pub fn load_pack_pointer<C: MouseCpp>(
    c: &mut C,
    file: &core::ffi::CStr,
    screen: usize,
    base: &SurfaceDescription,
    slot: &mut *mut c_void,
) -> i32 {
    let Some((pack, shift, drop)) = with_pack(|p| pointer_pack(p, file)) else {
        return NOT_FOUND;
    };
    let Ok(found) = c.find_file(screen, &pack).0 else {
        return NOT_FOUND;
    };
    let (mut result, [width, height]) = read_pointer_size(c, &found);
    let size = base.mWidth << (shift + drop);
    if result == OK && (width != size || height != size) {
        result = FAILED; // not a 32x32 pointer at the pack's scale
    }
    let mut d = *base;
    d.mWidth = width;
    d.mHeight = height;
    let mut created = if result == OK {
        let full = c.screen_create_surface(screen, MouseSurface(d));
        result = full.status;
        if result == OK {
            result = c.surf_load_png(full.surface as usize, &found);
        }
        Some(full)
    } else {
        None
    };
    c.file_close(&found);
    core::mem::drop(found);
    if result == OK && drop > 0 {
        d.mWidth = width >> drop;
        d.mHeight = height >> drop;
        let scaled = c.screen_create_surface(screen, MouseSurface(d));
        result = scaled.status;
        if result == OK {
            let source = GeRectangle { bottom: height as f32, right: width as f32, ..Default::default() };
            let destination = GeRectangle { bottom: d.mHeight as f32, right: d.mWidth as f32, ..Default::default() };
            let full = created.as_ref().expect("decoded pointer");
            result = c.surf_copy(full.surface as usize, scaled.surface as usize, source, destination);
        }
        created = Some(scaled);
    }
    if result != OK {
        if texture_pack_log() {
            let name = pack.to_string_lossy();
            eprintln!("texture pack: {name} not used ({width}x{height}, error {result})");
        }
        return result;
    }
    let created = created.expect("decoded pointer");
    let surface = created.surface;
    c.surf_set_logical_shift(surface as usize, shift as u32);
    c.surf_set_transparency(surface as usize);
    created.install(slot);
    if texture_pack_log() {
        let s = surface as usize;
        let name = pack.to_string_lossy();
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

/// `RTSMouse::LoadPointer`: a 32x32 pointer picture (PNG, the texture pack's first) from the texture path into
/// `*slot` (created if needed), blue transparent; the first error of finding, loading and closing the file.
pub fn load_pointer<C: MouseCpp>(c: &mut C, file: &core::ffi::CStr, screen: usize, slot: &mut *mut c_void) -> i32 {
    let mode = c.screen_mode(screen);
    let d = description(&mode, 1, true);
    if load_pack_pointer(c, file, screen, &d, slot) == OK {
        return OK;
    }
    if !slot.is_null() && c.surf_logical_shift(*slot as usize) != 0 {
        // was a pack pointer: back to 32x32 pixels
        c.surf_dereference(std::mem::take(slot));
    }
    if slot.is_null() {
        let created = c.screen_create_surface(screen, MouseSurface(d));
        if created.status != OK {
            return created.status;
        }
        created.install(slot);
    }
    let found = match c.find_file(screen, file).0 {
        Ok(file) => file,
        Err(error) => return error,
    };
    let surface = *slot as usize;
    let mut result = c.surf_load_png(surface, &found);
    let close = c.file_close(&found);
    if result == OK {
        result = close;
    }
    core::mem::drop(found);
    c.surf_set_transparency(surface);
    result
}

/// `RTSMouse::Load`: the ten pointer pictures and the two 32x32 save-under surfaces on a screen; the first error.
pub fn load<C: MouseCpp>(
    c: &mut C,
    frame: &mut EeGfxMouseFrame,
    screen: usize,
    load_one: &mut dyn FnMut(&mut C, &core::ffi::CStr, &mut *mut c_void) -> i32,
    verify: &mut dyn FnMut(bool, u32, &'static [u8]),
) -> i32 {
    let mode = c.screen_mode(screen);
    let mut result = OK;
    for (file, slot) in POINTER_FILES.iter().zip(&mut frame.pointers) {
        result = load_one(c, file, slot);
        if result != OK {
            break;
        }
    }
    if result == OK {
        let d = description(&mode, 0, false);
        for (save, line) in frame.saves.iter_mut().zip([349, 356]) {
            if save.surface.is_null() {
                let created = c.screen_create_surface(screen, MouseSurface(d));
                result = created.status;
                if result == OK {
                    created.install(&mut save.surface);
                }
                verify(result == OK, line, b"theResult == keseOK");
            }
        }
    }
    frame.just_loaded = true; // the next restore only clears the flag, even on failure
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
    let (signals, desktop) = {
        let f = mf(c, mouse);
        (f.signals.clone(), [f.mDesktopWidth, f.mDesktopHeight])
    };
    let x = i.entity(AXIS_X);
    let y = i.entity(AXIS_Y);
    let wheel = i.entity(AXIS_Z);
    if !signals.frozen() {
        let axes = [i.normalized(x), i.normalized(y)];
        let (mut min_x, mut min_y) = (MIN_X.load(Ordering::Relaxed), MIN_Y.load(Ordering::Relaxed));
        let m = signals.move_by(desktop, axes, &mut min_x, &mut min_y);
        MIN_X.store(min_x, Ordering::Relaxed);
        MIN_Y.store(min_y, Ordering::Relaxed);
        if m.min_x_changed {
            c.debug_out_long(c"!MinXValue now %ld\n", min_x);
        }
        if m.min_y_changed {
            c.debug_out_long(c"!MinYValue now %ld\n", min_y);
        }
    }
    signals.set_wheel(if wheel != 0 { i.value(wheel) } else { 0 });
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
    let mut host = ee_base::shim::ShimFfi;
    let lock = mf(&mut host, mouse).mRenderLock;
    section_ref(lock.cast()).enter(&ee_base::ts::PlatHost);
    let f = mf(&mut host, mouse);
    let shift = f.signals.shift_mode();
    let mut surfaces = &super::ge_direct::MOUSE_SURFACES;
    f.mFrame.begin(&mut surfaces, f.signals.position(), f.signals.pointer() as u32, f.signals.overlay() as u32, shift);
}

#[cfg(not(test))]
pub(crate) fn end_frame_direct(mouse: usize) {
    let f = mf(&mut ee_base::shim::ShimFfi, mouse);
    let mut surfaces = &super::ge_direct::MOUSE_SURFACES;
    f.mFrame.end(&mut surfaces);
    section_ref(f.mRenderLock.cast()).leave(&ee_base::ts::PlatHost);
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

    /// Load the game's extra pictures before the engine's ten base pictures.
    pub fn load_direct(mouse: usize, screen: usize, extra: &[&core::ffi::CStr; 14]) -> i32 {
        let frame = &mut mf(&mut Ffi, mouse).mFrame;
        for (file, slot) in extra.iter().zip(&mut frame.pointers[POINTER_FILES.len()..]) {
            let result = load_pointer(&mut Ffi, file, screen, slot);
            if result != OK {
                return result;
            }
        }
        let mut one = |c: &mut Ffi, file: &core::ffi::CStr, slot: &mut *mut c_void| load_pointer(c, file, screen, slot);
        load(&mut Ffi, frame, screen, &mut one, &mut verify)
    }

    use ee_base::input::bindings::EntityHandle;

    /// The Rust mouse device.
    pub(super) struct Input;
    impl MouseInput for Input {
        fn entity(&mut self, index: u32) -> usize {
            EntityHandle::mouse(index).0
        }
        fn normalized(&mut self, entity: usize) -> i32 {
            EntityHandle(entity).normalized_value()
        }
        fn value(&mut self, entity: usize) -> i32 {
            EntityHandle(entity).value()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::shim::ShimFake;

    fn record() -> Box<EeRtsMouseFields> {
        Box::new(EeRtsMouseFields {
            mDesktopHeight: 0,
            mDesktopWidth: 0,
            signals: {
                let signals = MouseSignals::default();
                signals.set_wheel(5);
                signals.set_pointer(3);
                signals.set_frozen(true);
                signals.set_shift_mode(true);
                Arc::new(signals)
            },
            mBA2: true,
            mFrame: Box::default(),
            mRenderLock: core::ptr::null_mut(),
            mInputLock: core::ptr::null_mut(),
        })
    }

    #[test]
    fn construction_sets_the_defaults_and_the_desktop() {
        use core::mem::{offset_of, size_of};
        let f = initial_fields((1920, 1080));
        assert_eq!(
            offset_of!(EeRtsMouseFields, mRenderLock) - offset_of!(EeRtsMouseFields, mFrame),
            size_of::<usize>()
        );
        assert!(f.mFrame.just_loaded && !f.mFrame.in_frame);
        assert_eq!((f.mDesktopWidth, f.mDesktopHeight, f.signals.overlay(), f.signals.pointer()), (1920, 1080, 8, 0));
        assert!(!f.signals.frozen() && !f.signals.shift_mode() && !f.mBA2);
        assert_eq!(f.signals.sensitivity(), 1.0);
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
        assert_eq!(f.signals.wheel(), -120);
        assert_eq!(i.1, ["entity(0)", "entity(1)", "entity(2)", "value(3)"]);
        // no wheel device: 0
        let mut c = ShimFake::default();
        c.answer("fields", &[&mut *f as *mut _ as i64]);
        let mut i = FakeInput(vec![1, 2], vec![]);
        update(&mut c, &mut i, 9);
        assert_eq!(f.signals.wheel(), 0);
    }

    #[test]
    fn a_free_mouse_reads_its_axes() {
        let mut f = record();
        f.signals.set_frozen(false);
        f.mDesktopWidth = 100;
        f.mDesktopHeight = 100;
        f.signals.set_sensitivity(1.0);
        f.signals.set_bounds(GeRectangle { bottom: 100.0, left: 0.0, right: 100.0, top: 0.0 }, true);
        f.signals.set_position(Ge2DPoint { x: 10.0, y: 10.0 });
        let mut c = ShimFake::default();
        c.answer("fields", &[&mut *f as *mut _ as i64]);
        let mut i = FakeInput(vec![1, 2, 0], vec![]);
        update(&mut c, &mut i, 9);
        assert_eq!(i.1, ["entity(0)", "entity(1)", "entity(2)", "normalized(1)", "normalized(2)"]);
        assert_eq!(f.signals.wheel(), 0);
        assert_eq!((f.signals.position().x, f.signals.position().y), (10.0, 10.0), "no motion, no move");
    }

    #[test]
    fn load_stops_at_the_first_failed_pointer_and_clears_the_restore_flag() {
        let mut c = ShimFake::default();
        let mut frame = EeGfxMouseFrame::new();
        frame.just_loaded = false;
        let mut seen = Vec::new();
        let mut one = |_: &mut ShimFake, file: &core::ffi::CStr, _slot: &mut *mut c_void| {
            seen.push(file.to_str().unwrap().to_string());
            if seen.len() == 3 {
                5
            } else {
                0
            }
        };
        let r = load(&mut c, &mut frame, 2, &mut one, &mut |_, _, _| {});
        assert_eq!(r, 5);
        assert_eq!(
            seen,
            ["Textures\\Normal Pointer.png", "Textures\\Attack Pointer.png", "Textures\\Invalid Target Pointer.png"]
        );
        assert_eq!(c.count("screen_create_surface"), 0);
        assert!(frame.just_loaded);
        // all ten: the two save-under surfaces are created
        let mut c = ShimFake::default();
        let mut loaded = 0;
        let mut ok = |_: &mut ShimFake, _: &core::ffi::CStr, slot: &mut *mut c_void| {
            loaded += 1;
            *slot = core::ptr::dangling_mut();
            0
        };
        let mut lines = Vec::new();
        let r = load(&mut c, &mut frame, 2, &mut ok, &mut |ok, l, _| lines.push((ok, l)));
        assert_eq!(r, 0);
        assert_eq!(loaded, 10);
        assert!(frame.pointers[..10].iter().all(|slot| !slot.is_null()));
        assert!(frame.pointers[10..].iter().all(|slot| slot.is_null()));
        assert_eq!(c.count("screen_create_surface"), 2);
        assert_eq!(lines, [(true, 349), (true, 356)]);
    }

    #[test]
    fn pointer_pack_owns_the_path_and_scale_from_one_lookup() {
        let mut pack = TexturePack::default();
        let file = c"Textures\\Normal Pointer.png";
        assert!(pointer_pack(&pack, file).is_none());
        pack.set(b"high", 3, 1);
        let (name, shift, drop) = pointer_pack(&pack, file).unwrap();
        pack.set(b"", 3, 1);
        assert!(pointer_pack(&pack, file).is_none());
        assert_eq!(name.as_bytes(), b"high\\Normal Pointer.png");
        assert_eq!((shift, drop), (2, 1));
        pack.set(b"high", 1, 1);
        assert!(pointer_pack(&pack, file).is_none());
        pack.set(b"high", 2, 0);
        let long = std::ffi::CString::new(format!("Textures\\{}", "x".repeat(1024))).unwrap();
        assert_eq!(pointer_pack(&pack, &long).unwrap().0.as_bytes_with_nul().len(), 1024);
    }

    #[test]
    fn pointer_image_read_stops_at_the_first_failure() {
        let mut c = ShimFake::default();
        let file = TextureFile { owner: crate::gamecpp::OwnedPtr::new(7, |_| {}) };
        c.answer("file_open_read", &[37, 0, 0, 0]);
        c.answer("file_png_dimensions", &[0, 64, 128]);
        c.answer("file_rewind", &[11, 0]);
        assert_eq!(read_pointer_size(&mut c, &file), (37, [0; 2]));
        assert_eq!(c.count("file_png_dimensions"), 0);
        assert_eq!(read_pointer_size(&mut c, &file), (FAILED, [0; 2]));
        assert_eq!(c.count("file_rewind"), 0);
        assert_eq!(read_pointer_size(&mut c, &file), (11, [64; 2]));
        assert_eq!(read_pointer_size(&mut c, &file), (OK, [128; 2]));
    }

    #[test]
    fn a_failed_lookup_releases_an_unexpected_spec_and_a_success_transfers_it_once() {
        use core::sync::atomic::AtomicUsize;
        static FREES: AtomicUsize = AtomicUsize::new(0);
        let spec = || {
            crate::gamecpp::OwnedPtr::new(7, |handle| {
                assert_eq!(handle, 7);
                FREES.fetch_add(1, Ordering::Relaxed);
            })
        };
        assert_eq!(TextureLookup::from_spec(37, spec()).0.unwrap_err(), 37);
        assert_eq!(FREES.load(Ordering::Relaxed), 1);
        let file = TextureLookup::from_spec(OK, spec()).0.unwrap();
        assert_eq!(FREES.load(Ordering::Relaxed), 1);
        drop(file);
        assert_eq!(FREES.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn created_surfaces_release_failed_results_and_replaced_slots_once() {
        static RELEASES: AtomicI32 = AtomicI32::new(0);
        let make = |status, address| CreatedSurface {
            status,
            surface: core::ptr::with_exposed_provenance_mut(address),
            release: |pointer| {
                RELEASES.fetch_add(pointer as i32, Ordering::Relaxed);
            },
        };
        drop(make(FAILED, 1));
        assert_eq!(RELEASES.load(Ordering::Relaxed), 1);
        let mut slot = core::ptr::with_exposed_provenance_mut(2);
        make(OK, 4).install(&mut slot);
        assert_eq!(slot as usize, 4);
        assert_eq!(RELEASES.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn pointer_creation_failure_never_uses_a_null_surface() {
        assert_eq!(CreatedSurface::new(OK, core::ptr::null_mut()).status, FAILED);
        let mut c = ShimFake::default();
        let mut slot = core::ptr::null_mut();
        c.answer("screen_create_surface", &[17]);
        assert_eq!(load_pointer(&mut c, c"x", 2, &mut slot), 17);
        assert!(slot.is_null());
        assert_eq!(c.count("find_file"), 0);
        assert_eq!(c.count("surf_set_transparency"), 0);
    }

    #[test]
    fn lookup_and_decode_failures_keep_the_first_error() {
        let mut c = ShimFake::default();
        let mut slot = core::ptr::null_mut();
        c.answer("find_file", &[-19, 0x42]);
        c.answer("surf_load_png", &[23]);
        c.answer("file_close", &[29]);
        assert_eq!(load_pointer(&mut c, c"x", 2, &mut slot), 19);
        assert_eq!(c.count("file_close"), 0);
        assert_eq!(load_pointer(&mut c, c"x", 2, &mut slot), 23);
        assert_eq!(c.count("file_close"), 1);
        assert_eq!(c.count("screen_create_surface"), 1);
    }

    #[test]
    fn a_pointer_without_a_pack_loads_from_the_path() {
        let mut c = ShimFake::default();
        let mut slot: *mut c_void = core::ptr::null_mut();
        c.answer("screen_create_surface", &[0]);
        c.answer("find_file", &[0x44]);
        c.answer("surf_load_png", &[0]);
        c.answer("file_close", &[6]);
        let r = load_pointer(&mut c, c"Textures\\Normal Pointer.png", 2, &mut slot);
        assert_eq!(r, 6, "the close's error counts once the load succeeded");
        let names: Vec<&str> = c.log.iter().map(|l| l.split('(').next().unwrap()).collect();
        assert_eq!(
            names,
            [
                "screen_mode",
                "screen_create_surface",
                "find_file",
                "surf_load_png",
                "file_close",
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
