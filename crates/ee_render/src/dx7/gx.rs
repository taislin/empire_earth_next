//! The GX bridge for the DX7 display plug-in: calls `crate::gx::ffi` directly in safe Rust.
//! Not compiled in `cargo test` (no wgpu in the test binary): the logic is tested through [`crate::dx7::state::Device`]
//! and [`crate::dx7::api::Gx`] with a recorder.
#![allow(clippy::useless_conversion, clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref)]

use core::ffi::{c_char, c_void};

use crate::dx7::api::*;
use crate::dx7::state::Device;
use crate::gx::abi::{
    GxColorKey, GxColorValue, GxLight, GxMaterial, GxMatrix, GxPixelFormat, GxRect, GxSCaps, GxSurfaceDesc, GxVector,
    GxViewport, Rect,
};
use crate::gx::ffi as gxffi;

use ee_base::plat_core::time::PlatSleep;

/// `GXDevice*`.
#[derive(Clone, Copy)]
pub struct RawDevice(pub *mut c_void);

impl RawDevice {
    pub fn set_transform(self, kind: u32, matrix: &[f32; 16]) -> i32 {
        gxffi::device_set_transform(self.0, kind, &GxMatrix { m: *matrix })
    }

    pub fn set_render_state_raw(self, state: u32, value: u32) -> i32 {
        gxffi::device_set_render_state(self.0, state, u64::from(value))
    }

    pub fn set_material(self, material: *const c_void) {
        // SAFETY: caller passes a live GxMaterial pointer
        let m = unsafe { *(material as *const GxMaterial) };
        gxffi::device_set_material(self.0, m);
    }

    pub fn draw_primitive(self, primitive: u32, buffer: *mut c_void, start: u32, count: u32) -> i32 {
        gxffi::device_draw(self.0, primitive, buffer, start, count, None) as i32
    }

    pub fn draw_indexed(
        self,
        primitive: u32,
        buffer: *mut c_void,
        start: u32,
        count: u32,
        ix: *const u16,
        n: u32,
    ) -> i32 {
        // SAFETY: caller passes `n` valid u16 indices when `ix` is non-null
        let indices = (!ix.is_null()).then(|| unsafe { core::slice::from_raw_parts(ix, n as usize) });
        gxffi::device_draw(self.0, primitive, buffer, start, count, indices) as i32
    }
}

/// `GXSurface::GetRenderScale`: the GPU copy's pixels per logical pixel.
pub fn surface_render_scale(s: H) -> f32 {
    gxffi::surface_render_scale(s)
}

/// `GXDevice::GetLight`: the light's type, diffuse colour and direction (what the terrain lighting reads).
pub fn device_light(device: H, index: u32) -> (u32, [f32; 3], [f32; 3]) {
    let light = gxffi::device_get_light(device, index).unwrap_or_default();
    let d = light.dcvDiffuse;
    let dir = light.dvDirection;
    (light.dltType, [d.r, d.g, d.b], [dir.x, dir.y, dir.z])
}

/// `PlatSleep(0)`.
pub fn yield_now() {
    PlatSleep(0);
}

impl Device for RawDevice {
    fn set_render_state(&mut self, state: u32, value: u32) -> i32 {
        gxffi::device_set_render_state(self.0, state, u64::from(value)) as i32
    }

    fn set_stage_state(&mut self, stage: u32, state: u32, value: u32) -> i32 {
        gxffi::device_set_stage_state(self.0, stage, state, u64::from(value)) as i32
    }

    fn set_texture(&mut self, stage: u32, surface: *mut c_void) -> i32 {
        gxffi::device_set_texture(self.0, stage, surface) as i32
    }

    fn set_material_white(&mut self) -> i32 {
        let white = GxColorValue { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
        let material = GxMaterial {
            diffuse: white,
            ambient: white,
            specular: GxColorValue::default(),
            emissive: GxColorValue::default(),
            power: 0.0,
        };
        gxffi::device_set_material(self.0, material) as i32
    }
}

pub struct RawHost;

impl Host for RawHost {
    fn sleep(&mut self, milliseconds: u32) {
        PlatSleep(milliseconds)
    }
    fn record_native_error(&mut self, error: i32) {
        ee_base::error::ee_error_record_native(error as i32 as u32);
    }
}

/// The GX shim's behaviour for the plug-in's calls.
pub struct RawGx;

fn rect_c(r: IRect) -> GxRect {
    GxRect { x1: r.left as i32, y1: r.top as i32, x2: r.right as i32, y2: r.bottom as i32 }
}

fn win_rect(r: IRect) -> Rect {
    Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
}

fn pixel_format(p: &GxPixelFormat) -> PixelFormat {
    PixelFormat {
        dwFlags: p.dwFlags as u32,
        dwFourCC: p.dwFourCC as u32,
        dwRGBBitCount: p.dwRGBBitCount as u32,
        dwRBitMask: p.dwRBitMask as u32,
        dwGBitMask: p.dwGBitMask as u32,
        dwBBitMask: p.dwBBitMask as u32,
        dwRGBAlphaBitMask: p.dwRGBAlphaBitMask as u32,
    }
}

fn surface_desc_c(desc: &SurfaceDesc) -> GxSurfaceDesc {
    GxSurfaceDesc {
        dwSize: core::mem::size_of::<GxSurfaceDesc>() as u32,
        dwFlags: desc.dwFlags as u32,
        dwHeight: desc.dwHeight as u32,
        dwWidth: desc.dwWidth as u32,
        lPitch: 0,
        dwBackBufferCount: desc.dwBackBufferCount as u32,
        dwMipMapCount: desc.dwMipMapCount as u32,
        dwRefreshRate: desc.dwRefreshRate as u32,
        lpSurface: NULL,
        ddckCKSrcBlt: GxColorKey::default(),
        ddpfPixelFormat: GxPixelFormat {
            dwSize: core::mem::size_of::<GxPixelFormat>() as u32,
            dwFlags: desc.format.dwFlags as u32,
            dwFourCC: desc.format.dwFourCC as u32,
            dwRGBBitCount: desc.format.dwRGBBitCount as u32,
            dwRBitMask: desc.format.dwRBitMask as u32,
            dwGBitMask: desc.format.dwGBitMask as u32,
            dwBBitMask: desc.format.dwBBitMask as u32,
            dwRGBAlphaBitMask: desc.format.dwRGBAlphaBitMask as u32,
        },
        ddsCaps: GxSCaps { dwCaps: desc.ddsCaps as u32, dwCaps2: desc.ddsCaps2 as u32 },
    }
}

fn surface_desc(desc: &GxSurfaceDesc) -> SurfaceDesc {
    SurfaceDesc {
        dwFlags: desc.dwFlags as u32,
        dwHeight: desc.dwHeight as u32,
        dwWidth: desc.dwWidth as u32,
        dwBackBufferCount: desc.dwBackBufferCount as u32,
        dwMipMapCount: desc.dwMipMapCount as u32,
        dwRefreshRate: desc.dwRefreshRate as u32,
        format: pixel_format(&desc.ddpfPixelFormat),
        ddsCaps: desc.ddsCaps.dwCaps as u32,
        ddsCaps2: desc.ddsCaps.dwCaps2 as u32,
    }
}

impl Gx for RawGx {
    fn surface_release(&mut self, s: H) {
        gxffi::surface_release(s);
    }
    fn surface_add_attached(&mut self, s: H, o: H) -> i32 {
        gxffi::surface_add_attached(s, o) as i32
    }
    fn surface_delete_attached(&mut self, s: H, o: H) -> i32 {
        gxffi::surface_delete_attached(s, o) as i32
    }
    fn surface_get_attached(&mut self, s: H, caps: u32) -> H {
        gxffi::surface_get_attached(s, caps).1
    }
    fn surface_blt(
        &mut self,
        s: H,
        dst: Option<IRect>,
        src: H,
        src_rect: Option<IRect>,
        flags: u32,
        fill: Option<u32>,
    ) -> i32 {
        gxffi::surface_blt(s, dst.map(win_rect), src, src_rect.map(win_rect), flags, fill.unwrap_or(0)) as i32
    }
    fn surface_flip(&mut self, s: H, flags: u32) -> i32 {
        gxffi::surface_flip(s, flags) as i32
    }
    fn surface_lock(&mut self, s: H) -> Locked {
        match gxffi::surface_lock(s, None, 0) {
            Ok(desc) => Locked { result: GX_OK, memory: desc.lpSurface, pitch: desc.lPitch as i32 },
            Err(result) => Locked { result: result as i32, memory: NULL, pitch: 0 },
        }
    }
    fn surface_unlock(&mut self, s: H) -> i32 {
        gxffi::surface_unlock(s) as i32
    }
    fn surface_set_color_key(&mut self, s: H, color: u32) -> i32 {
        gxffi::surface_set_color_key(s, Some(color)) as i32
    }
    fn surface_restore(&mut self, _s: H) -> i32 {
        GX_OK
    }
    fn vb_release(&mut self, b: H) {
        gxffi::vb_release(b);
    }
    fn vb_lock(&mut self, b: H, _flags: u32) -> (i32, *mut c_void) {
        let (data, _size) = gxffi::vb_lock(b);
        (GX_OK, data)
    }
    fn vb_unlock(&mut self, _b: H) -> i32 {
        GX_OK
    }
    fn dd_create(&mut self) -> (i32, H) {
        let (r, out) = gxffi::dd_create();
        (r as i32, out)
    }
    fn dd_release(&mut self, dd: H) {
        gxffi::dd_release(dd);
    }
    fn dd_query_interface(&mut self, dd: H, iid: u32) -> (i32, H) {
        let (r, out) = gxffi::dd_query_interface(dd, iid);
        (r as i32, out)
    }
    fn dd_get_caps(&mut self, _dd: H) -> (i32, Caps) {
        let caps = gxffi::dd_get_caps();
        (GX_OK, Caps { dwCaps: caps.dwCaps as u32, dwFXCaps: caps.dwFXCaps as u32 })
    }
    fn dd_enum_display_modes(&mut self, _dd: H, f: &mut dyn FnMut(&SurfaceDesc)) -> i32 {
        gxffi::dd_enum_display_modes(|desc| f(&surface_desc(desc))) as i32
    }
    fn dd_get_display_mode(&mut self, dd: H) -> (i32, SurfaceDesc) {
        (GX_OK, surface_desc(&gxffi::dd_get_display_mode(dd)))
    }
    fn dd_set_display_mode(&mut self, dd: H, w: u32, h: u32, bits: u32, _rate: u32, _flags: u32) -> i32 {
        gxffi::dd_set_display_mode(dd, w as u32, h as u32, bits as u32) as i32
    }
    fn dd_set_cooperative_level(&mut self, dd: H, window: H, flags: u32) -> i32 {
        gxffi::dd_set_cooperative_level(dd, window, flags as u32) as i32
    }
    fn dd_create_surface(&mut self, dd: H, desc: &SurfaceDesc) -> (i32, H) {
        let (r, out) = gxffi::dd_create_surface(dd, &surface_desc_c(desc));
        (r as i32, out)
    }
    fn dd_get_available_vid_mem(&mut self, _dd: H, _caps: u32) -> (i32, u32, u32) {
        let (total, free) = gxffi::dd_get_available_vid_mem();
        (GX_OK, total as u32, free as u32)
    }
    fn dd_get_device_identifier(&mut self, _dd: H) -> (i32, Identifier) {
        let (text, vendor, device) = gxffi::dd_get_device_identifier();
        (GX_OK, Identifier { description: text.into_bytes().into_iter().take(511).collect(), vendor, device })
    }
    fn dd_test_cooperative_level(&mut self, _dd: H) -> i32 {
        GX_OK
    }
    fn dd_restore_all_surfaces(&mut self, _dd: H) -> i32 {
        GX_OK
    }
    fn dd_enum_devices(&mut self, _dd: H, f: &mut dyn FnMut(DevCaps) -> bool) -> i32 {
        gxffi::dd_enum_devices(|caps| {
            f(DevCaps { dwDevCaps: caps.dwDevCaps as u32, dwDeviceRenderBitDepth: caps.dwDeviceRenderBitDepth as u32 })
        }) as i32
    }
    fn dd_create_device(&mut self, _dd: H, _iid: u32, target: H) -> (i32, H) {
        let (r, out) = gxffi::dd_create_device(target);
        (r as i32, out)
    }
    fn dd_create_vertex_buffer(&mut self, _dd: H, _caps: u32, fvf: u32, count: u32) -> (i32, H) {
        let (r, out) = gxffi::dd_create_vertex_buffer(fvf as u32, count as u32);
        (r as i32, out)
    }
    fn device_release(&mut self, d: H) {
        gxffi::device_release(d);
    }
    fn device_get_caps(&mut self, _d: H) -> DevCaps {
        let caps = gxffi::device_get_caps();
        DevCaps { dwDevCaps: caps.dwDevCaps as u32, dwDeviceRenderBitDepth: caps.dwDeviceRenderBitDepth as u32 }
    }
    fn device_enum_texture_formats(&mut self, _d: H, f: &mut dyn FnMut(&PixelFormat) -> bool) -> i32 {
        gxffi::device_enum_texture_formats(|fmt| f(&pixel_format(fmt))) as i32
    }
    fn device_begin_scene(&mut self, _d: H) -> i32 {
        gxffi::device_begin_scene() as i32
    }
    fn device_end_scene(&mut self, _d: H) -> i32 {
        GX_OK
    }
    fn device_set_render_target(&mut self, d: H, s: H) -> i32 {
        gxffi::device_set_render_target(d, s) as i32
    }
    fn device_set_viewport(&mut self, d: H, v: &Viewport) -> i32 {
        let c = GxViewport {
            dwX: v.dwX,
            dwY: v.dwY,
            dwWidth: v.dwWidth,
            dwHeight: v.dwHeight,
            dvMinZ: v.dvMinZ,
            dvMaxZ: v.dvMaxZ,
        };
        gxffi::device_set_viewport(d, c) as i32
    }
    fn device_clear(&mut self, d: H, rect: IRect, flags: u32, color: u32, z: f32) -> i32 {
        let c = rect_c(rect);
        gxffi::device_clear(d, Some(&[c]), flags, color, z) as i32
    }
    fn device_set_transform(&mut self, d: H, state: u32, m: &[f32; 16]) -> i32 {
        gxffi::device_set_transform(d, state, &GxMatrix { m: *m }) as i32
    }
    fn device_set_render_state(&mut self, d: H, state: u32, value: u32) -> i32 {
        gxffi::device_set_render_state(d, state, u64::from(value)) as i32
    }
    fn device_set_stage_state(&mut self, d: H, stage: u32, state: u32, value: u32) -> i32 {
        gxffi::device_set_stage_state(d, stage, state, u64::from(value)) as i32
    }
    fn device_set_light(&mut self, d: H, index: u32, l: &Light) -> i32 {
        let light = GxLight {
            dltType: l.kind as u32,
            dcvDiffuse: GxColorValue { r: l.diffuse[0], g: l.diffuse[1], b: l.diffuse[2], a: 0.0 },
            dcvSpecular: GxColorValue::default(),
            dcvAmbient: GxColorValue::default(),
            dvPosition: GxVector { x: l.position[0], y: l.position[1], z: l.position[2] },
            dvDirection: GxVector { x: l.direction[0], y: l.direction[1], z: l.direction[2] },
            dvRange: l.range,
            dvFalloff: 0.0,
            dvAttenuation0: l.attenuation[0],
            dvAttenuation1: l.attenuation[1],
            dvAttenuation2: l.attenuation[2],
            dvTheta: 0.0,
            dvPhi: 0.0,
        };
        gxffi::device_set_light(d, index, light) as i32
    }
    fn device_light_enable(&mut self, d: H, index: u32, on: bool) -> i32 {
        gxffi::device_light_enable(d, index, on) as i32
    }
    fn device_validate(&mut self, _d: H) -> (i32, u32) {
        (GX_OK, 1)
    }
}

/// `GXDirectDrawEnumerateEx`.
pub(crate) unsafe fn direct_draw_enumerate(
    callback: unsafe extern "C" fn(*mut c_void, *mut c_char, *mut c_char, *mut c_void, *mut c_void) -> i32,
    context: *mut c_void,
) -> i32 {
    // SAFETY: caller's contract
    unsafe { gxffi::dd_enumerate(callback, context) as i32 }
}
