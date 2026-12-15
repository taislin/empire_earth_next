//! `DX7Surface` whole (`Common/DX7Surface.cpp`, deleted): the description, the attached surfaces, the transparency
//! colour, the GX surface, the parent screen, the lock's memory and pitch and the lock flags, with every method of the
//! class over [`crate::surface`]'s GX calls and [`crate::filter`]'s bilinear copies. The C++ class keeps its vtable
//! (the game calls it through `GESurface`), the `GESurface` base (the reference count, the logical-size members) and
//! one member, the object; every call on another C++ object is one host operation ([`EeDx7ObjOp`], shared with
//! [`crate::scrobj`]).
//!
//! No reference to an object lives across a host call: a dereference may delete a surface (its destructor runs
//! [`EeDx7Surface::destroy`]), so each method works on the raw pointer and copies out what it needs first.
#![allow(clippy::missing_safety_doc, clippy::not_unsafe_ptr_arg_deref, clippy::unnecessary_cast)] // c_ulong differs per target

use core::ffi::c_void;
use ee_base::math::types::GeRectangle;

use crate::ge::pixel;

use crate::dx7::api::*;
use crate::dx7::filter::{copy_with_filter, PixelOps, Rect};
use crate::dx7::surface::{self, LogicalMetrics};

/// The calls `DX7Screen` and `DX7Surface` make on C++ objects. `obj` is the object called; `a`, `b` as each says.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeDx7ObjOp {
    /// `new UString(*(const UString*)obj)`.
    NameNew = 1,
    /// `delete (UString*)obj`.
    NameDelete,
    /// `new DX7Surface((GXSurface*)obj, *(const GESurfaceDescription*)a, (DX7Screen*)b)`, as its `GESurface*`.
    SurfaceNew,
    /// The object of `static_cast<DX7Surface*>((GESurface*)obj)`.
    SurfaceObject,
    /// `obj->Reference()` (a surface).
    SurfaceReference,
    /// `obj->Dereference()` (a surface).
    SurfaceDereference,
    /// `obj->GetAllocatedSize()`.
    SurfaceAllocatedSize,
    /// `*(LogicalMetrics*)a`: the surface's logical-size members and its pixel size.
    SurfaceMetrics,
    /// `((DX7Screen*)obj)->CreateAWindow({0, 0}, 16, 16, "TestWindowClass", "", *(GEWindow**)a, 2, NULL)`.
    ProbeWindow,
    /// `((GEWindow*)obj)->GetOSRepresentation()`.
    WindowOs,
    /// `delete (GEWindow*)obj`.
    WindowDelete,
    /// `TSThread::DispatchWindowEvents()`.
    DispatchEvents,
}

/// The host of the screen and surface objects.
pub type EeDx7ObjHostFn = unsafe fn(op: EeDx7ObjOp, obj: *mut c_void, a: isize, b: isize) -> isize;

/// The game's `DX7ObjectHost` (only `ProbeWindow` and `WindowDelete` stay C++).
static GAME_OBJ_HOST: std::sync::atomic::AtomicPtr<c_void> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

#[allow(dead_code)]
pub(crate) fn set_game_obj_host(host: EeDx7ObjHostFn) {
    GAME_OBJ_HOST.store(host as *mut c_void, std::sync::atomic::Ordering::Release);
}

#[allow(dead_code)]
pub(crate) fn game_obj_host() -> EeDx7ObjHostFn {
    let p = GAME_OBJ_HOST.load(std::sync::atomic::Ordering::Acquire);
    assert!(!p.is_null(), "DX7ObjectHost not registered");
    // SAFETY: stored by `set_game_obj_host` as `EeDx7ObjHostFn`
    unsafe { core::mem::transmute::<*mut c_void, EeDx7ObjHostFn>(p) }
}

/// The operations that end in Rust (LLE/UI round 2), made here: a surface's object, reference, allocated size and
/// logical metrics read in place (a `GESurface` is `cppobj::CppSurface`), a window's platform window (a `GEWindow` is
/// its Rust object) and the window events' dispatch (ee_base ts). `None`: the host's (every operation under `cargo
/// test`, whose replays' fake hosts answer them).
///
/// # Safety
/// `obj` is the live C++ object the operation names; `a` as [`EeDx7ObjOp`] says.
pub(crate) unsafe fn direct_op(host: EeDx7ObjHostFn, op: EeDx7ObjOp, obj: H, a: isize, b: isize) -> Option<isize> {
    if cfg!(test) {
        return None;
    }
    use crate::ge::cppobj::{self, CppSurface};
    let cpp = obj as usize;
    Some(match op {
        EeDx7ObjOp::NameNew => cppobj::owned::str_new_copy(cpp) as isize,
        EeDx7ObjOp::NameDelete => {
            cppobj::owned::str_delete(cpp);
            0
        }
        EeDx7ObjOp::SurfaceNew => {
            #[cfg(not(test))]
            {
                cppobj::made::surface_make(host, obj, a as *const SurfaceDescription, b as *mut c_void) as isize
            }
            #[cfg(test)]
            {
                let _ = (host, b);
                0
            }
        }
        EeDx7ObjOp::SurfaceDereference => {
            cppobj::release(cpp);
            0
        }
        EeDx7ObjOp::SurfaceObject => cppobj::counted::<EeDx7Surface>(cpp) as isize,
        EeDx7ObjOp::SurfaceReference => {
            cppobj::reference(cpp);
            0
        }
        EeDx7ObjOp::SurfaceAllocatedSize => EeDx7Surface::allocated_size(cppobj::counted(cpp)) as isize,
        EeDx7ObjOp::SurfaceMetrics => {
            let c = &*(cpp as *const CppSurface);
            let d = (*c.counted.rust.cast::<EeDx7Surface>()).desc;
            *(a as *mut LogicalMetrics) = LogicalMetrics {
                logical_width: c.logical_width,
                logical_height: c.logical_height,
                pixel_width: d.mWidth,
                pixel_height: d.mHeight,
                logical_shift: c.logical_shift,
            };
            0
        }
        EeDx7ObjOp::WindowOs => crate::ge::smallobj::ee_ge_win_os(cppobj::plain(cpp)) as isize,
        EeDx7ObjOp::DispatchEvents => {
            ee_base::ts::ee_ts_dispatch_window_events();
            0
        }
        _ => return None,
    })
}

/// `GEUnpack*`/`GEPackColor` of the bilinear copy: the Graphics Engine's format tables (`ee_ge::pixel`).
pub(crate) struct FormatOps(pub(crate) u32);

#[allow(clippy::unnecessary_cast)]
impl PixelOps for FormatOps {
    fn unpack_red(&self, p: u32) -> u8 {
        pixel::unpack_red(self.0, p as u32)
    }
    fn unpack_green(&self, p: u32) -> u8 {
        pixel::unpack_green(self.0, p as u32)
    }
    fn unpack_blue(&self, p: u32) -> u8 {
        pixel::unpack_blue(self.0, p as u32)
    }
    fn unpack_alpha(&self, p: u32) -> u8 {
        pixel::unpack_alpha(self.0, p as u32)
    }
    fn pack(&self, red: i32, green: i32, blue: i32, alpha: i32) -> u32 {
        // `GEPackColor(format, (unsigned long)(long)red, ...)`
        pixel::pack(self.0, red as u32, green as u32, blue as u32, alpha as u32) as u32
    }
}

impl From<GeRectangle> for Rect {
    fn from(rect: GeRectangle) -> Self {
        Self { left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom }
    }
}

/// The surface.
pub struct EeDx7Surface {
    host: EeDx7ObjHostFn,
    /// The C++ surface (`this`, as its `GESurface*`).
    pub(crate) owner: H,
    /// `mDescription`.
    pub desc: SurfaceDescription,
    /// `mAttachedSurfaces` (`GESurface*`).
    pub attached: Vec<H>,
    /// `mTransparencyColor` (a `GEColor`: red, green, blue).
    pub transparency: [f32; 3],
    /// `mSurface`.
    pub gx: H,
    /// `mParentScreen` (a `GEScreen*`).
    pub parent: H,
    /// `mMemoryAddress` (`Lock`).
    pub memory: *mut c_void,
    /// `mBytesPerRow` (`Lock`).
    pub bytes_per_row: u32,
    /// `mIsLocked`.
    pub locked: bool,
    /// `mIsTextLocked`.
    pub text_locked: bool,
    /// The store gate's memory (`surfstore.rs`; None in the game).
    pub store: Option<Box<crate::dx7::surfstore::StoreMem>>,
}

/// # Safety
/// `p` is live; the reference is not held across a host call.
unsafe fn sf<'a>(p: *mut EeDx7Surface) -> &'a mut EeDx7Surface {
    // SAFETY: the caller's contract
    unsafe { &mut *p }
}

/// Copy a locked 32-bit image without including row padding or assuming alignment.
fn packed_pixels(bytes: &[u8], pitch: usize, size: [u32; 2]) -> Option<Vec<u32>> {
    let [width, height] = size.map(|v| v as usize);
    let row = width.checked_mul(4)?;
    if row == 0 || height == 0 || pitch < row {
        return None;
    }
    let length = (height - 1).checked_mul(pitch)?.checked_add(row)?;
    let data = bytes.get(..length)?;
    let mut out = Vec::with_capacity(width.checked_mul(height)?);
    for line in data.chunks(pitch) {
        out.extend(line[..row].as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes));
    }
    Some(out)
}

#[test]
fn pixels_skip_padding_and_reject_short_or_overflowing_rows() {
    let bytes = [1, 0, 0, 0, 99, 2, 0, 0, 0];
    assert_eq!(packed_pixels(&bytes, 5, [1, 2]), Some(vec![1, 2]));
    assert_eq!(packed_pixels(&bytes[..8], 5, [1, 2]), None);
    assert_eq!(packed_pixels(&bytes, 3, [1, 2]), None);
    assert_eq!(packed_pixels(&bytes, usize::MAX, [1, 2]), None);
}

#[cfg(not(test))]
impl EeDx7Surface {
    /// Snapshot the current lock. The caller can drop the lock before processing pixels.
    pub fn locked_pixels32(&self) -> Option<Vec<u32>> {
        if !self.locked || self.desc.mPixelDepth != 32 {
            return None;
        }
        let copy =
            |bytes: &[u8]| packed_pixels(bytes, self.bytes_per_row as usize, [self.desc.mWidth, self.desc.mHeight]);
        if let Some(store) = &self.store {
            return copy(&store.pixels);
        }
        crate::gx::ffi::with_surface_bytes(self.gx, copy)
    }
}

impl EeDx7Surface {
    /// A host call made by surface `p`.
    ///
    /// # Safety
    /// `p` is live; the operation's arguments are as [`EeDx7ObjOp`] describes.
    unsafe fn op(p: *mut Self, op: EeDx7ObjOp, obj: H, a: isize, b: isize) -> isize {
        // SAFETY: the caller's contract (the host is copied out before the call)
        let host = unsafe { sf(p).host };
        // SAFETY: the caller's contract
        if let Some(r) = unsafe { direct_op(host, op, obj, a, b) } {
            return r;
        }
        // SAFETY: the host's contract
        unsafe { host(op, obj, a, b) }
    }

    /// The object of another surface (`static_cast<DX7Surface*>(surface)`).
    ///
    /// # Safety
    /// `p` is live; `surface` is a live `DX7Surface`.
    pub unsafe fn object_of(p: *mut Self, surface: H) -> *mut Self {
        // SAFETY: the caller's contract
        unsafe { Self::op(p, EeDx7ObjOp::SurfaceObject, surface, 0, 0) as *mut Self }
    }

    /// A host call made by surface `p` (the store gate's surfaces, `surfstore.rs`).
    ///
    /// # Safety
    /// As [`Self::op`].
    pub(crate) unsafe fn host_op(p: *mut Self, op: EeDx7ObjOp, obj: H, a: isize, b: isize) -> isize {
        // SAFETY: the caller's contract
        unsafe { Self::op(p, op, obj, a, b) }
    }

    /// The logical shift of the C++ surface `surface` (its member, read in place: `cppobj.rs` CppSurface).
    ///
    /// # Safety
    /// `surface` is a live C++ `GESurface`.
    pub(crate) unsafe fn shift_of(surface: H) -> u32 {
        // SAFETY: the caller's contract
        unsafe { (*(surface as *const crate::ge::cppobj::CppSurface)).logical_shift }
    }

    /// Whether this surface is one of the store gate's memory surfaces.
    fn is_store(&self) -> bool {
        self.store.is_some()
    }

    /// `GESurface`'s logical members and the pixel size of `surface` (`DX7Metrics`).
    ///
    /// # Safety
    /// `p` is live; `surface` is a live surface.
    unsafe fn metrics(p: *mut Self, surface: H) -> LogicalMetrics {
        let mut m = LogicalMetrics::default();
        // SAFETY: the caller's contract
        unsafe { Self::op(p, EeDx7ObjOp::SurfaceMetrics, surface, &mut m as *mut LogicalMetrics as isize, 0) };
        m
    }

    /// `DX7Surface(inSurface, inDescription, inParentScreen)`: unlocked, no attachments.
    pub fn create(host: EeDx7ObjHostFn, owner: H, gx: H, desc: SurfaceDescription, parent: H) -> *mut Self {
        Box::into_raw(Box::new(EeDx7Surface {
            host,
            owner,
            desc,
            attached: Vec::new(),
            transparency: [1.0; 3], // GEColor(): white
            gx,
            parent,
            memory: NULL,
            bytes_per_row: 0,
            locked: false,
            text_locked: false,
            store: None,
        }))
    }

    /// `~DX7Surface`: ends any text lock, dereferences the attached surfaces, releases the GX surface (not a back
    /// buffer's: the flip chain owns it), then frees the object.
    ///
    /// # Safety
    /// `p` was made by [`Self::create`] and is not used again.
    pub unsafe fn destroy<G: Gx>(p: *mut Self, gx: &mut G) {
        sf(p).text_unlock();
        let attached = sf(p).attached.clone();
        for surface in attached {
            Self::op(p, EeDx7ObjOp::SurfaceDereference, surface, 0, 0);
        }
        if sf(p).desc.mType != 7 && !sf(p).is_store() {
            gx.surface_release(sf(p).gx);
        }
        drop(Box::from_raw(p));
    }

    /// `AttachSurface`: attaches `surface` and keeps a reference to it; native error on failure.
    ///
    /// # Safety
    /// `p` is live; `surface` is a live `DX7Surface`.
    pub unsafe fn attach<G: Gx, O: Host>(p: *mut Self, gx: &mut G, host: &mut O, surface: H) -> i32 {
        if sf(p).is_store() {
            return K_FAILED;
        }
        let other = sf(Self::object_of(p, surface)).gx;
        let result = surface::attach(gx, host, sf(p).gx, other);
        if result == K_OK {
            Self::op(p, EeDx7ObjOp::SurfaceReference, surface, 0, 0);
            sf(p).attached.push(surface);
        }
        result
    }

    /// The first attached surface, or null for an empty chain.
    #[cfg(not(test))]
    pub(crate) fn first_attached(&self) -> H {
        self.attached.first().copied().unwrap_or(NULL)
    }

    /// Clearing the whole surface needs no logical rectangle or host metrics.
    pub fn clear_full<G: Gx, O: Host>(&self, gx: &mut G, host: &mut O, color: [f32; 3], alpha: f32) -> i32 {
        if self.is_store() {
            return K_OK;
        }
        let fill = pixel::pack_float(self.desc.mPixelFormat, color[0], color[1], color[2], alpha) as u32;
        surface::clear(gx, host, self.gx, None, fill)
    }

    /// Clear a logical rectangle or the entire surface when no bounds are supplied.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn clear<G: Gx, O: Host>(
        p: *mut Self,
        gx: &mut G,
        host: &mut O,
        rect: Option<GeRectangle>,
        color: [f32; 3],
        alpha: f32,
    ) -> i32 {
        let Some(rect) = rect else {
            return sf(p).clear_full(gx, host, color, alpha);
        };
        if sf(p).is_store() {
            return K_OK;
        }
        let fill = pixel::pack_float(sf(p).desc.mPixelFormat, color[0], color[1], color[2], alpha) as u32;
        let m = Self::metrics(p, sf(p).owner);
        let pixels = Some(surface::to_irect(surface::pixel_rect(rect.into(), Some(&m))));
        surface::clear(gx, host, sf(p).gx, pixels, fill)
    }

    /// `CopyTo`: blits a logical source rectangle onto `target`'s logical rectangle, optionally colour-keyed.
    ///
    /// # Safety
    /// `p` is live; `target` is a live `DX7Surface`.
    pub unsafe fn copy_to<G: Gx, O: Host>(
        p: *mut Self,
        gx: &mut G,
        host: &mut O,
        target: H,
        source: GeRectangle,
        destination: GeRectangle,
        transparent: bool,
    ) -> i32 {
        if sf(p).is_store() {
            return crate::dx7::surfstore::copy(p, target, source, destination, false);
        }
        let source_metrics = Self::metrics(p, sf(p).owner);
        let target_metrics = Self::metrics(p, target);
        let s = surface::to_irect(surface::pixel_rect(source.into(), Some(&source_metrics)));
        let d = surface::to_irect(surface::pixel_rect(destination.into(), Some(&target_metrics)));
        let target_gx = sf(Self::object_of(p, target)).gx;
        surface::copy_to(gx, host, sf(p).gx, target_gx, s, d, transparent)
    }

    /// `CopyWithFilter`: the logical rectangles in each surface's pixels, then the 32-bit or 16-bit bilinear copy by this
    /// surface's depth.
    ///
    /// # Safety
    /// `p` is live; `target` is a live `DX7Surface`.
    pub unsafe fn copy_with_filter<G: Gx, O: Host>(
        p: *mut Self,
        gx: &mut G,
        host: &mut O,
        target: H,
        source: GeRectangle,
        destination: GeRectangle,
    ) -> i32 {
        if sf(p).is_store() {
            return crate::dx7::surfstore::copy(p, target, source, destination, true);
        }
        let source_metrics = Self::metrics(p, sf(p).owner);
        let s = surface::pixel_rect(source.into(), Some(&source_metrics));
        let target_metrics = Self::metrics(p, target);
        let d = surface::pixel_rect(destination.into(), Some(&target_metrics));
        let t = Self::object_of(p, target);
        Self::copy_filtered(p, gx, host, t, s, d, sf(p).desc.mPixelDepth == 32)
    }

    /// `Copy16BitWithFilter`/`Copy32BitWithFilter`: locks both, copies, unlocks; returns this surface's `Unlock`
    /// result (a failed target lock is not reported).
    ///
    /// # Safety
    /// `p` and `t` are live.
    #[allow(clippy::too_many_arguments)]
    unsafe fn copy_filtered<G: Gx, O: Host>(
        p: *mut Self,
        gx: &mut G,
        host: &mut O,
        t: *mut Self,
        s: Rect,
        d: Rect,
        wide: bool,
    ) -> i32 {
        let result = sf(p).lock(gx, host);
        if result != K_OK {
            return result;
        }
        if sf(t).lock(gx, host) == K_OK {
            let ops = FormatOps(sf(p).desc.mPixelFormat);
            let (source, target) = (sf(p).memory, sf(t).memory);
            if wide {
                let (sp, tp) = (sf(p).bytes_per_row / 4, sf(t).bytes_per_row / 4);
                let (source, target) = (source.cast::<u32>(), target.cast::<u32>());
                copy_with_filter(
                    &ops,
                    s,
                    d,
                    sp,
                    tp,
                    |i| *source.offset(i as isize),
                    |i, v| *target.add(i as usize) = v,
                );
            } else {
                let (sp, tp) = (sf(p).bytes_per_row / 2, sf(t).bytes_per_row / 2);
                let (source, target) = (source.cast::<u16>(), target.cast::<u16>());
                copy_with_filter(
                    &ops,
                    s,
                    d,
                    sp,
                    tp,
                    |i| u32::from(*source.offset(i as isize)),
                    |i, v| *target.add(i as usize) = v as u16,
                );
            }
            sf(t).unlock(gx, host);
        }
        sf(p).unlock(gx, host)
    }

    /// `DetachSurface`: detaches the attached surface at `index` and drops its reference; native error on failure.
    ///
    /// # Safety
    /// `p` is live; `index` is one of its attached surfaces.
    pub unsafe fn detach<G: Gx, O: Host>(p: *mut Self, gx: &mut G, host: &mut O, index: usize) -> i32 {
        if sf(p).is_store() {
            return K_FAILED;
        }
        let surface = sf(p).attached[index];
        let other = sf(Self::object_of(p, surface)).gx;
        let result = surface::detach(gx, host, sf(p).gx, other);
        if result == K_OK {
            sf(p).attached.remove(index);
            Self::op(p, EeDx7ObjOp::SurfaceDereference, surface, 0, 0);
        }
        result
    }

    /// `Flip`.
    pub fn flip<G: Gx, O: Host>(&self, gx: &mut G, host: &mut O, wait: bool) -> i32 {
        if self.is_store() {
            return K_OK;
        }
        surface::flip(gx, host, self.gx, wait)
    }

    /// `GetAllocatedSize`: this surface's bytes plus every attached surface's.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn allocated_size(p: *mut Self) -> u32 {
        let d = sf(p).desc;
        let mut size = match &sf(p).store {
            Some(m) => m.pixels.len() as u32,
            None => surface::own_size(d.mPixelDepth as u32, d.mHeight as u32, d.mWidth as u32) as u32,
        };
        let mut i = 0;
        while i < sf(p).attached.len() {
            let child = sf(p).attached[i];
            size = size.wrapping_add(Self::op(p, EeDx7ObjOp::SurfaceAllocatedSize, child, 0, 0) as u32);
            i += 1;
        }
        size
    }

    /// `Lock`: records the memory address and row pitch.
    pub fn lock<G: Gx, O: Host>(&mut self, gx: &mut G, host: &mut O) -> i32 {
        if let Some(m) = self.store.as_mut() {
            m.lock_count += 1;
            self.memory = m.pixels.as_mut_ptr().cast();
            self.locked = true;
            return K_OK;
        }
        let outcome = surface::lock(gx, host, self.gx);
        if outcome.locked {
            self.memory = outcome.memory;
            self.locked = true;
            self.bytes_per_row = outcome.pitch as u32;
        }
        outcome.result
    }

    /// `RestoreSurface`.
    pub fn restore<G: Gx, O: Host>(&self, gx: &mut G, host: &mut O) -> i32 {
        if self.is_store() {
            return K_OK;
        }
        surface::restore(gx, host, self.gx)
    }

    /// `SetTransparencyColor`: the source colour key of transparent blits.
    pub fn set_transparency_color<G: Gx>(&mut self, gx: &mut G, color: [f32; 3]) {
        self.transparency = color;
        if self.is_store() {
            return;
        }
        let key = pixel::pack_float(self.desc.mPixelFormat, color[0], color[1], color[2], 1.0) as u32;
        surface::set_transparency_color(gx, self.gx, key);
    }

    /// `TextLock`.
    pub fn text_lock(&mut self) -> i32 {
        if self.store.is_some() {
            return K_OK;
        }
        let (next, result) = surface::text_lock(self.text_locked);
        self.text_locked = next;
        result
    }

    /// `TextUnlock`.
    pub fn text_unlock(&mut self) -> i32 {
        if self.store.is_some() {
            return K_OK;
        }
        let (next, result) = surface::text_unlock(self.text_locked);
        self.text_locked = next;
        result
    }

    /// `Unlock` (an unlocked surface is not an error).
    pub fn unlock<G: Gx, O: Host>(&mut self, gx: &mut G, host: &mut O) -> i32 {
        if self.is_store() {
            // the memory is the lock's alone
            self.locked = false;
            self.memory = NULL;
            return K_OK;
        }
        let (result, cleared) = surface::unlock(gx, host, self.gx);
        if cleared {
            self.locked = false;
        }
        result
    }

    /// `GetWidth`/`GetHeight`: the explicit logical size when set, else the pixels shifted by the logical shift (never
    /// below 1).
    pub fn logical_size(&self, set: u32, shift: u32, height: bool) -> u32 {
        let (d, store) = (self.desc, self.store.is_some());
        let pixels = if height { d.mHeight } else { d.mWidth };
        if store {
            // the store gate's: the pixels shifted, as its memory surfaces answered
            return pixels.wrapping_shr(shift as u32);
        }
        if set != 0 {
            set
        } else if shift == 0 || pixels.wrapping_shr(shift as u32) == 0 {
            pixels
        } else {
            pixels.wrapping_shr(shift as u32)
        }
    }
}

#[cfg(not(test))]
pub use ffi::*;

#[cfg(not(test))]
mod ffi {
    use super::*;
    use crate::dx7::gx::RawGx;

    pub unsafe fn ee_dx7sf_new(
        host: EeDx7ObjHostFn,
        owner: *mut c_void,
        gx: *mut c_void,
        description: *const SurfaceDescription,
        parent: *mut c_void,
    ) -> *mut EeDx7Surface {
        let p = EeDx7Surface::create(host, owner, gx, *description, parent);
        if crate::dx7::surfstore::on() {
            crate::dx7::surfstore::init(p);
        }
        p
    }

    pub unsafe fn ee_dx7sf_destroy(p: *mut EeDx7Surface) {
        EeDx7Surface::destroy(p, &mut RawGx)
    }
}
