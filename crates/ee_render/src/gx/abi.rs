//! The C ABI's data: C-layout mirrors of `include/gx/GX.h`'s structures and the DirectX 7 constants GX uses.
//! `unsigned long` and `long` keep their C meaning (`c_ulong`/`c_long`, 32 bits on Windows and 64 on Unix); the rest of
//! the crate works in `u32`/`i32`, which is what these values are.

#![allow(non_snake_case)]

use std::ffi::c_void;

pub type GxResult = i32;

// the DirectX 7 constants: C++ has them as include/gx/GX.h's macros and enums, so they stay out of the generated header
pub use crate::gx::consts::*;

/// cbindgen:ignore
/// `RECT`: `LONG` is 32 bits everywhere (Windows' `long`, `platform/wintypes.h`'s `int32_t`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The C ABI's name of [`Rect`]: Windows' `RECT` (`platform/wintypes.h` off Windows), defined by neither generated
/// header (cbindgen.toml's exclude).
#[allow(clippy::upper_case_acronyms)]
pub type RECT = Rect;

impl Rect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Rect { left, top, right, bottom }
    }

    /// The whole of a surface of this size.
    pub fn whole(width: u32, height: u32) -> Self {
        Rect::new(0, 0, width as i32, height as i32)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GxPixelFormat {
    pub dwSize: u32,
    pub dwFlags: u32,
    pub dwFourCC: u32,
    pub dwRGBBitCount: u32,
    pub dwRBitMask: u32,
    pub dwGBitMask: u32,
    pub dwBBitMask: u32,
    pub dwRGBAlphaBitMask: u32,
}

impl GxPixelFormat {
    pub const fn rgb(bits: u32, r: u32, g: u32, b: u32) -> Self {
        Self::with_flags(GXPF_RGB, bits, r, g, b, 0)
    }

    pub const fn rgba(bits: u32, r: u32, g: u32, b: u32, a: u32) -> Self {
        Self::with_flags(GXPF_RGB | GXPF_ALPHAPIXELS, bits, r, g, b, a)
    }

    pub const fn with_flags(flags: u32, bits: u32, r: u32, g: u32, b: u32, a: u32) -> Self {
        GxPixelFormat {
            dwSize: std::mem::size_of::<GxPixelFormat>() as u32,
            dwFlags: flags as u32,
            dwFourCC: 0,
            dwRGBBitCount: bits as u32,
            dwRBitMask: r as u32,
            dwGBitMask: g as u32,
            dwBBitMask: b as u32,
            dwRGBAlphaBitMask: a as u32,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GxSCaps {
    pub dwCaps: u32,
    pub dwCaps2: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GxColorKey {
    pub dwColorSpaceLowValue: u32,
    pub dwColorSpaceHighValue: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GxSurfaceDesc {
    pub dwSize: u32,
    pub dwFlags: u32,
    pub dwHeight: u32,
    pub dwWidth: u32,
    pub lPitch: i32,
    pub dwBackBufferCount: u32,
    pub dwMipMapCount: u32,
    pub dwRefreshRate: u32,
    pub lpSurface: *mut c_void,
    pub ddckCKSrcBlt: GxColorKey,
    pub ddpfPixelFormat: GxPixelFormat,
    pub ddsCaps: GxSCaps,
}

impl Default for GxSurfaceDesc {
    fn default() -> Self {
        // SAFETY: all zeroes is a valid value of every field (integers, a null pointer)
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GxCaps {
    pub dwSize: u32,
    pub dwCaps: u32,
    pub dwFXCaps: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GxBltFx {
    pub dwSize: u32,
    pub dwFillColor: u32,
}

#[repr(C)]
pub struct GxDeviceIdentifier {
    pub szDescription: [std::ffi::c_char; 512],
    pub dwVendorId: u32,
    pub dwDeviceId: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GxDeviceDesc {
    pub dwDevCaps: u32,
    pub dwDeviceRenderBitDepth: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GxVertexBufferDesc {
    pub dwSize: u32,
    pub dwCaps: u32,
    pub dwFVF: u32,
    pub dwNumVertices: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GxViewport {
    pub dwX: u32,
    pub dwY: u32,
    pub dwWidth: u32,
    pub dwHeight: u32,
    pub dvMinZ: f32,
    pub dvMaxZ: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GxRect {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

/// Row-major: `m[r * 4 + c]` is `_{r+1}{c+1}`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GxMatrix {
    pub m: [f32; 16],
}

impl GxMatrix {
    pub fn identity() -> Self {
        let mut m = [0.0; 16];
        m[0] = 1.0;
        m[5] = 1.0;
        m[10] = 1.0;
        m[15] = 1.0;
        GxMatrix { m }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GxColorValue {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GxVector {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GxMaterial {
    pub diffuse: GxColorValue,
    pub ambient: GxColorValue,
    pub specular: GxColorValue,
    pub emissive: GxColorValue,
    pub power: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GxLight {
    pub dltType: u32,
    pub dcvDiffuse: GxColorValue,
    pub dcvSpecular: GxColorValue,
    pub dcvAmbient: GxColorValue,
    pub dvPosition: GxVector,
    pub dvDirection: GxVector,
    pub dvRange: f32,
    pub dvFalloff: f32,
    pub dvAttenuation0: f32,
    pub dvAttenuation1: f32,
    pub dvAttenuation2: f32,
    pub dvTheta: f32,
    pub dvPhi: f32,
}

/// cbindgen:ignore
/// `platform/PlatFont.h`'s `PlatFontTarget`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct PlatFontTarget {
    pub mPixels: *mut c_void,
    pub mPitch: i32,
    pub mWidth: i32,
    pub mHeight: i32,
    pub mFlags: u32,
    pub mScale: f32,
}

/// `GXTestSetPresentHook`'s hook (tools/harness/presentation_bridge.c).
pub type PresentHook = extern "C" fn(*mut c_void, *mut c_void);
/// A `GXSurface::TextCallback` (a pointer where the C++ callback takes a reference).
pub type TextCallback = extern "C" fn(*const PlatFontTarget, i32, i32, *mut c_void) -> bool;

/// cbindgen:ignore
/// `PLAT_FONT_TARGET_PREMULTIPLIED`.
pub const PLAT_FONT_TARGET_PREMULTIPLIED: u32 = 1;

/// cbindgen:ignore
/// `platform/PlatWindow.h`'s `PlatNativeWindow`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct NativeWindow {
    pub kind: i32,
    pub display: *mut c_void,
    pub window: *mut c_void,
}

impl Default for NativeWindow {
    fn default() -> Self {
        NativeWindow { kind: 0, display: std::ptr::null_mut(), window: std::ptr::null_mut() }
    }
}

/// cbindgen:ignore
pub const PLAT_NATIVE_WIN32: i32 = 1;
/// cbindgen:ignore
pub const PLAT_NATIVE_X11: i32 = 2;
/// cbindgen:ignore
pub const PLAT_NATIVE_WAYLAND: i32 = 3;
/// cbindgen:ignore
pub const PLAT_NATIVE_METAL: i32 = 4;

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn results_keep_their_c_bits() {
        assert_eq!(GXERR_GENERIC as u32, 0x8000_4005);
        assert_eq!(GXERR_NOTFOUND as u32, 0x8876_0000 | 255);
        assert_eq!(GXERR_NOTLOCKED as u32, 0x8876_0248);
        // fixed 32-bit `i32`: negative on every platform
        assert_eq!(GXERR_UNSUPPORTED.signum(), -1);
    }

    #[test]
    fn structure_layouts_match_the_header() {
        let ul = size_of::<u32>();
        assert_eq!(size_of::<GxPixelFormat>(), 8 * ul);
        assert_eq!(offset_of!(GxPixelFormat, dwRBitMask), 4 * ul);
        assert_eq!(size_of::<GxCaps>(), 3 * ul);
        assert_eq!(size_of::<GxBltFx>(), 2 * ul);
        assert_eq!(size_of::<GxDeviceDesc>(), 2 * ul);
        assert_eq!(size_of::<GxVertexBufferDesc>(), 4 * ul);
        assert_eq!(size_of::<Rect>(), 16);
        assert_eq!(size_of::<GxRect>(), 4 * size_of::<i32>());
        assert_eq!(size_of::<GxMatrix>(), 64);
        assert_eq!(size_of::<GxColorValue>(), 16);
        assert_eq!(size_of::<GxVector>(), 12);
        assert_eq!(size_of::<GxMaterial>(), 4 * 16 + 4);
        assert_eq!(offset_of!(GxSurfaceDesc, lPitch), 4 * ul);
        assert_eq!(offset_of!(GxSurfaceDesc, lpSurface), if ul == 4 { 32 } else { 64 });
        assert_eq!(offset_of!(GxSurfaceDesc, ddpfPixelFormat), offset_of!(GxSurfaceDesc, ddckCKSrcBlt) + 2 * ul);
        assert_eq!(offset_of!(GxViewport, dvMinZ), 4 * ul);
        assert_eq!(size_of::<PlatFontTarget>(), 32);
        assert_eq!(offset_of!(GxLight, dvRange) - ul.max(4), 16 * 3 + 12 * 2);
        assert_eq!(size_of::<GxDeviceIdentifier>(), 512 + 2 * ul);
    }

    #[test]
    fn identity_is_diagonal() {
        let m = GxMatrix::identity();
        assert_eq!((m.m[0], m.m[5], m.m[10], m.m[15]), (1.0, 1.0, 1.0, 1.0));
        assert_eq!(m.m[1], 0.0);
    }

    #[test]
    fn pixel_format_helpers_set_their_flags() {
        let f = GxPixelFormat::rgba(32, 0xff0000, 0xff00, 0xff, 0xff00_0000);
        assert_eq!(f.dwFlags as u32, GXPF_RGB | GXPF_ALPHAPIXELS);
        assert_eq!(f.dwSize as usize, size_of::<GxPixelFormat>());
        assert_eq!(GxPixelFormat::rgb(16, 0xf800, 0x7e0, 0x1f).dwFlags as u32, GXPF_RGB);
    }

    #[test]
    fn surface_desc_defaults_to_zero() {
        let d = GxSurfaceDesc::default();
        assert_eq!(d.dwSize, 0);
        assert!(d.lpSurface.is_null());
    }

    #[test]
    fn rect_whole_covers_the_surface() {
        assert_eq!(Rect::whole(640, 480), Rect::new(0, 0, 640, 480));
    }
}
