//! TEST ONLY: the store gate's memory surfaces (tools/eemodel/storegate). While the store capture is on
//! (`ee_ge_store_capture`, before the gate makes its screen), every surface and screen made is the game's own Rust
//! object ([`EeDx7Surface`], [`crate::dx7::scrobj::EeDx7Screen`]) with no GX device behind it: a surface's pixels are
//! memory ([`StoreMem`]), rows of `width * bytes + 8` bytes (8 bytes past each row, so that a loader's row skip shows)
//! and one byte past the last, zero-filled when made; a MIP-mapped texture's next levels (each half the last, at
//! least 1) are made with it as its attached surfaces. The copies are nearest pixel (`CopyTo`) and the average of the
//! source block per byte (`CopyWithFilter`); attaching and detaching fail, the GX calls answer zero. This is what
//! the gate's own C++ memory surfaces did before (their digests are unchanged).
#![allow(clippy::unnecessary_cast)] // c_ulong and c_long differ per target

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use crate::dx7::api::*;
use crate::dx7::surfobj::{EeDx7ObjOp, EeDx7Surface};

/// A memory surface's state beside its object's fields (the lock's memory is `pixels` while locked).
pub struct StoreMem {
    pub pixels: Vec<u8>,
    /// The locks made (the digest reads it).
    pub lock_count: u32,
}

static ON: AtomicBool = AtomicBool::new(false);
/// The MIP level of the surface made next (a level's constructor makes the next level).
static NEXT_LEVEL: AtomicI32 = AtomicI32::new(0);

/// Memory surfaces from now on (or not).
pub fn set_on(on: bool) {
    ON.store(on, Ordering::SeqCst);
}

/// Whether surfaces and screens made now are memory ones.
pub fn on() -> bool {
    ON.load(Ordering::SeqCst)
}

const MIP_MAPPED_TEXTURE: u32 = 6; // kSurfaceMipMappedTexture

/// Gives the new surface `p` its memory and, for a MIP-mapped texture, its next level (made through the host as the
/// game makes a surface: `new GESurface(NULL, description, parent)`).
///
/// # Safety
/// `p` was just made by [`EeDx7Surface::create`] for a live C++ surface.
pub unsafe fn init(p: *mut EeDx7Surface) {
    let level = NEXT_LEVEL.swap(0, Ordering::SeqCst) as i32;
    // SAFETY: the caller's contract (no reference is held across the host call)
    unsafe {
        let d = (*p).desc;
        let bytes_per_row = d.mWidth.wrapping_mul(d.mPixelDepth / 8).wrapping_add(8);
        (*p).bytes_per_row = bytes_per_row;
        let size = bytes_per_row as usize * d.mHeight as usize + 1;
        (*p).store = Some(Box::new(StoreMem { pixels: vec![0; size], lock_count: 0 }));
        if d.mType == MIP_MAPPED_TEXTURE && level + 1 < d.mMipLevelCount {
            let mut next = d;
            next.mWidth = if d.mWidth > 1 { d.mWidth / 2 } else { 1 };
            next.mHeight = if d.mHeight > 1 { d.mHeight / 2 } else { 1 };
            NEXT_LEVEL.store((level + 1) as i32, Ordering::SeqCst);
            let parent = (*p).parent;
            let surface = EeDx7Surface::host_op(
                p,
                EeDx7ObjOp::SurfaceNew,
                NULL,
                &next as *const SurfaceDescription as isize,
                parent as isize,
            ) as H;
            NEXT_LEVEL.store(0, Ordering::SeqCst);
            (*p).attached.push(surface);
        }
    }
}

/// A logical rectangle (a `GERectangle`) as pixel bounds (left, top, right, bottom) of a surface with `shift`.
///
/// # Safety
/// `r` points at a `GERectangle`.
unsafe fn pixel_rect(r: *const f32, shift: u32) -> (i64, i64, i64, i64) {
    // SAFETY: the caller's contract
    let r = unsafe { crate::dx7::surfobj::ge_rect(r) };
    let s = shift as u32;
    let at = |v: f32| ((v as i32) << s) as i64;
    (at(r.left), at(r.top), at(r.right), at(r.bottom))
}

/// `CopyTo` (`boxed` false: nearest pixel) and `CopyWithFilter` (true: the source block's average per byte) from the
/// memory surface `p` onto `target` (a C++ surface); fails unless the target is a memory surface of the same depth.
///
/// # Safety
/// `p` is a live memory surface, `target` NULL or a live C++ surface; the rectangles are `GERectangle`s.
pub unsafe fn copy(p: *mut EeDx7Surface, target: H, from: *const f32, to: *const f32, boxed: bool) -> i32 {
    // SAFETY: the caller's contract; the pixels are read and written through raw pointers (a copy within one surface
    // reads what it wrote, as the C++ did)
    unsafe {
        if target.is_null() {
            return K_FAILED;
        }
        let t = EeDx7Surface::object_of(p, target);
        let (sd, td) = ((*p).desc, (*t).desc);
        if (*t).store.is_none() || td.mPixelDepth != sd.mPixelDepth {
            return K_FAILED;
        }
        let (sl, st, sr, sb) = pixel_rect(from, EeDx7Surface::shift_of((*p).owner));
        let (dl, dt, dr, db) = pixel_rect(to, EeDx7Surface::shift_of(target));
        let bytes = (sd.mPixelDepth / 8) as i64;
        let (sw, sh, dw, dh) = (sr - sl, sb - st, dr - dl, db - dt);
        if sw <= 0 || sh <= 0 || dw <= 0 || dh <= 0 {
            return K_OK;
        }
        let (source_row, target_row) = ((*p).bytes_per_row as i64, (*t).bytes_per_row as i64);
        let source = (*p).store.as_ref().unwrap().pixels.as_ptr();
        let pixels = (*t).store.as_mut().unwrap().pixels.as_mut_ptr();
        let (swidth, sheight) = (sd.mWidth as i64, sd.mHeight as i64);
        for y in 0..dh {
            let ty = dt + y;
            if ty < 0 || ty >= td.mHeight as i64 {
                continue;
            }
            let y0 = st + y * sh / dh;
            let mut y1 = if boxed { st + (y + 1) * sh / dh } else { y0 + 1 };
            if y1 <= y0 {
                y1 = y0 + 1;
            }
            for x in 0..dw {
                let tx = dl + x;
                if tx < 0 || tx >= td.mWidth as i64 {
                    continue;
                }
                let x0 = sl + x * sw / dw;
                let mut x1 = if boxed { sl + (x + 1) * sw / dw } else { x0 + 1 };
                if x1 <= x0 {
                    x1 = x0 + 1;
                }
                for k in 0..bytes {
                    let (mut sum, mut count) = (0u64, 0u64);
                    for yy in y0..y1 {
                        for xx in x0..x1 {
                            if yy < 0 || xx < 0 || yy >= sheight || xx >= swidth {
                                continue;
                            }
                            sum += u64::from(*source.add((yy * source_row + xx * bytes + k) as usize));
                            count += 1;
                        }
                    }
                    *pixels.add((ty * target_row + tx * bytes + k) as usize) =
                        sum.checked_div(count).unwrap_or(0) as u8;
                }
            }
        }
        K_OK
    }
}
