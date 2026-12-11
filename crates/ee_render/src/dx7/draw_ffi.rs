//! `extern "C"` for the rasterizer's draw paths: the thin forwarders in `Common/DX7Rasterizer Draw*.cpp` call the
//! `ee_dx7r_draw_*` functions with the rasterizer's object (`rastobj.rs`); the rasterizer's own steps (the lock, the
//! modes, the texture, the vertex buffer, the base's visibility tests and viewport) are calls on it. The GE objects a
//! draw reads (a model, its materials, sub-models and arrays, a texture's frame, a text and its font, a vertex
//! array's vertices) are read in place (ee_ge `cppobj.rs`, R4.3 part 17; the C++ `ee_dx7cpp_*` seam is gone) and
//! the text functions are the platform's (`platform/PlatFont.h`). `screen` is the screen index. The Host holds only raw pointers; every access is a short field read or write, never
//! held across a call into C++.
#![allow(clippy::missing_safety_doc, clippy::unnecessary_cast)]

use core::ffi::{c_char, c_void};

use crate::dx7::draw::*;
use crate::dx7::draw2d::{self, Draw2DHost, TextHost, TextInfo, TextRect};
use crate::dx7::gx::{yield_now, RawDevice, RawGx, RawHost};
use crate::dx7::rastobj::{EeDx7RastOp, EeDx7Rasterizer};
use crate::dx7::state::ScreenState;
use crate::dx7::vertex::Dx7StdColorVertex;
use crate::ge::bmpobj::{ee_ge_bmp_texture, ee_ge_bmp_vertices};
use crate::ge::cppobj;
use crate::ge::prim::{ee_ge_prim_texture, ee_ge_prim_vertices, EeGePrim};
use crate::ge::rastobj::{ee_ge_rast_get, EeGeRastVal};
use crate::ge::smallobj::{
    ee_ge_font_os, ee_ge_font_value, ee_ge_text_alignment, ee_ge_text_color, ee_ge_text_font, ee_ge_text_location,
    ee_ge_text_string, ee_ge_text_transparent, EeGeFont, EeGeFontValue, EeGeText,
};
use crate::ge::texobj_tex::{ee_ge_tex_corner, ee_ge_tex_frame_uv_size, EeGeTexture};

/// cbindgen:ignore
mod cpp {

    pub(crate) use ee_base::plat_ui::font::PlatFontMetrics;

    // platform/PlatFont.h (ee_plat_ui)
    pub(crate) use ee_base::plat_ui::font::PlatFontDraw;
    pub(crate) use ee_base::plat_ui::font::PlatFontGetMetrics;
    pub(crate) use ee_base::plat_ui::font::PlatFontMeasure;
    pub(crate) use ee_base::plat_ui::font::PlatFontScaled;
}
use cpp::*;

/// The game's host: one rasterizer, one screen.
pub(crate) struct Host {
    pub rast: *mut EeDx7Rasterizer,
    pub screen: u32,
    pub state: *mut ScreenState,
}

impl Host {
    /// The draw host of screen `screen`.
    fn new(rast: &mut EeDx7Rasterizer, screen: u32) -> Host {
        let state = rast.record(screen);
        Host { rast, screen, state }
    }

    /// The drawing lock, entered or left.
    fn lock(&mut self, op: EeDx7RastOp) {
        // SAFETY: the rasterizer is live for the draw call; the host's contract
        unsafe {
            let lock = ee_ge_rast_get((&*self.rast).base(), EeGeRastVal::DrawingAccess) as Handle;
            EeDx7Rasterizer::op(self.rast, op, lock, 0, 0);
        }
    }

    fn device(&self) -> RawDevice {
        RawDevice(unsafe { (*self.state).mDevice })
    }

    fn vb(&self) -> *mut c_void {
        unsafe { (*self.state).mVertexBuffer }
    }
}

impl DrawHost for Host {
    fn enter(&mut self) {
        self.lock(EeDx7RastOp::LockEnter);
    }
    fn leave(&mut self) {
        self.lock(EeDx7RastOp::LockLeave);
    }
    fn set_2d_mode(&mut self) {
        // SAFETY: the rasterizer is live for the draw call
        unsafe { (&mut *self.rast).set_2d_mode(self.screen) };
    }
    fn set_texture(&mut self, texture: Handle) {
        // SAFETY: as above
        unsafe { EeDx7Rasterizer::set_texture(self.rast, texture, self.screen) };
    }
    fn set_shading_color_source(&mut self, source: u32) {
        // SAFETY: as above
        unsafe { (&*self.rast).set_shading_color_source(source as u32, self.screen) };
    }
    fn lock_vb(&mut self, count: u32) -> *mut Dx7StdColorVertex {
        // SAFETY: the record is live for the draw call (`LockVB`)
        crate::dx7::raster::lock_vb(&mut RawGx, &mut RawHost, unsafe { &mut *self.state }, count)
            as *mut Dx7StdColorVertex
    }
    fn unlock_vb(&mut self) -> LongResult {
        crate::dx7::raster::unlock_vb(&mut RawGx, &mut RawHost, self.vb()) as LongResult
    }
    fn vb_position(&self) -> u32 {
        unsafe { (*self.state).mVertexBufferPosition as u32 }
    }
    fn advance_vb(&mut self, count: u32) {
        unsafe { (*self.state).mVertexBufferPosition += count as u32 };
    }
    fn draw_primitive(&mut self, primitive: u32, start: u32, count: u32) -> i32 {
        self.device().draw_primitive(primitive, self.vb(), start, count)
    }
    fn draw_indexed(&mut self, primitive: u32, start: u32, count: u32, indices: *const u16, n: u32) -> i32 {
        self.device().draw_indexed(primitive, self.vb(), start, count, indices, n)
    }
    fn yield_now(&mut self) {
        yield_now();
    }
}

/// Element `index` of a `GELine` array: each element is one pointer, its Rust object (ee_ge prim.rs).
///
/// # Safety
/// `array` holds more than `index` elements.
unsafe fn prim_at(array: Handle, index: u32) -> *const EeGePrim {
    *array.cast::<*const EeGePrim>().add(index as usize)
}

// a bitmap is its Rust object (`GEBitmap::GetRust`), a line, point or rhombus a C++ array of them; the vertices are
// the C++ vertex array's
impl Draw2DHost for Host {
    fn bitmap_texture(&mut self, bitmap: Handle) -> Handle {
        unsafe { ee_ge_bmp_texture(bitmap.cast(), self.screen) }
    }
    fn bitmap_vertices(&mut self, bitmap: Handle) -> *mut Dx7StdColorVertex {
        unsafe { cppobj::vertices(ee_ge_bmp_vertices(bitmap.cast()) as usize) as *mut Dx7StdColorVertex }
    }
    fn line_texture(&mut self, lines: Handle) -> Handle {
        unsafe { ee_ge_prim_texture(prim_at(lines, 0), self.screen) }
    }
    fn line_vertices(&mut self, lines: Handle, index: u32) -> *mut Dx7StdColorVertex {
        unsafe { cppobj::vertices(ee_ge_prim_vertices(prim_at(lines, index)) as usize) as *mut Dx7StdColorVertex }
    }
    fn rhombus_vertices(&mut self, rhombus: Handle) -> *mut Dx7StdColorVertex {
        unsafe { cppobj::vertices(ee_ge_prim_vertices(prim_at(rhombus, 0)) as usize) as *mut Dx7StdColorVertex }
    }
    fn texture_frame(&mut self, texture: Handle) -> (f32, [f32; 2]) {
        // SAFETY: a live texture (`GetFrameUVSize`, `GetFrameTopLeftCorner`)
        unsafe {
            let t: *mut EeGeTexture = cppobj::counted(texture as usize);
            let c = *ee_ge_tex_corner(t);
            (ee_ge_tex_frame_uv_size(t), [c.u, c.v])
        }
    }
}

pub unsafe fn ee_dx7r_draw_bitmap(rast: *mut EeDx7Rasterizer, screen: u32, bitmap: Handle) -> i32 {
    let mut h = Host::new(&mut *rast, screen);
    draw2d::draw_bitmap(&mut h, bitmap)
}

pub unsafe fn ee_dx7r_draw_lines(rast: *mut EeDx7Rasterizer, screen: u32, lines: Handle, count: u32) -> i32 {
    let mut h = Host::new(&mut *rast, screen);
    draw2d::draw_lines(&mut h, lines, count)
}

pub unsafe fn ee_dx7r_draw_rhombus(rast: *mut EeDx7Rasterizer, screen: u32, rhombus: Handle) -> i32 {
    let mut h = Host::new(&mut *rast, screen);
    draw2d::draw_rhombus(&mut h, rhombus)
}

struct TextPlat {
    target: *const c_void,
}

impl TextHost for TextPlat {
    fn measure(&mut self, font: *const c_void, text: *const c_char, length: u32) -> i32 {
        unsafe { PlatFontMeasure(font.cast(), text, length) }
    }
    fn scaled(&mut self, font: *const c_void, scale: f32) -> *const c_void {
        unsafe { PlatFontScaled(font.cast(), scale).cast() }
    }
    fn font_height(&mut self, font: *const c_void) -> i32 {
        let mut m = PlatFontMetrics::default();
        unsafe { PlatFontGetMetrics(font.cast(), &mut m) };
        m.height
    }
    fn draw(
        &mut self,
        font: *const c_void,
        text: *const c_char,
        length: u32,
        x: i32,
        y: i32,
        color: u32,
        opaque: bool,
        background: u32,
        clip: &draw2d::TextClip,
    ) {
        unsafe {
            PlatFontDraw(
                font.cast(),
                text,
                length,
                x,
                y,
                color,
                opaque as i32,
                background,
                clip.as_ptr().cast(),
                self.target.cast(),
            )
        };
    }
}

/// `DX7TextInfoOf`: one text draw's inputs, read off the `GEText*` and its font. The length is the text's bytes, as
/// the platform's text functions take it (`GetLength` counts characters: under UTF-8, decision D6, it cut the text).
///
/// # Safety
/// `text` is a live `GEText` with a font.
unsafe fn text_info(text: Handle) -> TextInfo {
    let t: *mut EeGeText = cppobj::plain(text as usize);
    let font: *mut EeGeFont = cppobj::counted(ee_ge_text_font(t) as usize);
    let string = ee_ge_text_string(t) as usize;
    let location = *ee_ge_text_location(t);
    let color = |foreground| {
        let c = ee_ge_text_color(t, foreground);
        [*c, *c.add(1), *c.add(2)]
    };
    TextInfo {
        font: ee_ge_font_os(font),
        text: cppobj::wstr_text(string),
        length: cppobj::wstr_bytes(string),
        x: location.x,
        y: location.y,
        alignment: ee_ge_text_alignment(t),
        transparent: ee_ge_text_transparent(t),
        shadow_font: ee_ge_font_value(font, EeGeFontValue::Style) & 0x10 != 0,
        foreground: color(true),
        background: color(false),
    }
}

/// `DX7TextBounds` of a `GEText*`: `clip` may be null.
pub unsafe fn ee_dx7r_text_bounds(text: Handle, clip: *const TextRect, out: *mut TextRect) {
    let info = text_info(text);
    let bounds = draw2d::text_bounds(&mut TextPlat { target: core::ptr::null() }, &info, clip.as_ref());
    *out = bounds;
}

/// `DX7DrawTextPlat` (the `GXSurface::DrawText` callback) of a `GEText*`. `target` is the `PlatFontTarget*`. Returns false when the
/// font has no OS font.
#[allow(clippy::too_many_arguments)]
pub unsafe fn ee_dx7r_text_draw(
    text: Handle,
    clip: *const TextRect,
    origin_x: i32,
    origin_y: i32,
    target_width: i32,
    target_height: i32,
    target_scale: f32,
    target: *const c_void,
) -> bool {
    draw2d::text_draw(
        &mut TextPlat { target },
        &text_info(text),
        clip.as_ref(),
        origin_x,
        origin_y,
        target_width,
        target_height,
        target_scale,
    )
}

/// One text draw's state through `GXSurface::DrawText` (the callback's context).
struct TextJob {
    text: Handle,
    clip: *const TextRect,
    result: i32,
}

/// `DX7DrawTextPlat`: the `GXSurface::DrawText` callback; the target covers the surface from the origin. The font is
/// referenced around the draw, as the original did (the text holds it: the count never reaches zero here).
extern "C" fn text_job_draw(
    target: *const crate::gx::abi::PlatFontTarget,
    origin_x: i32,
    origin_y: i32,
    job: *mut c_void,
) -> bool {
    // SAFETY: the context is the TextJob of `draw_text`; the target is GX's for the call
    unsafe {
        let job = &mut *job.cast::<TextJob>();
        let font = ee_ge_text_font(cppobj::plain(job.text as usize)) as usize;
        cppobj::reference(font);
        let t = &*target;
        if !ee_dx7r_text_draw(
            job.text,
            job.clip,
            origin_x,
            origin_y,
            t.mWidth,
            t.mHeight,
            t.mScale,
            target.cast::<c_void>(),
        ) {
            job.result = 1; // kErrorNativeError
        }
        let counted = font as *mut cppobj::CppCounted;
        (*counted).count = (*counted).count.wrapping_sub(1);
        true
    }
}

/// `DX7DrawText`: a text drawn on a surface (`surface` its `GXSurface*`), aligned and shadowed, within `clip` (null:
/// none); kErrorNativeError when the draw or the surface fails.
///
/// # Safety
/// `text` is a live `GEText*`, `clip` null or valid, `surface` a live GX surface.
pub unsafe fn ee_dx7r_draw_text(text: Handle, clip: *const TextRect, surface: *mut c_void) -> i32 {
    let mut job = TextJob { text, clip, result: 0 };
    let mut bounds = TextRect { left: 0, top: 0, right: 0, bottom: 0 };
    ee_dx7r_text_bounds(text, clip, &mut bounds);
    let rect = crate::gx::abi::Rect { left: bounds.left, top: bounds.top, right: bounds.right, bottom: bounds.bottom };
    let drawn = crate::gx::ffi::gx_surface_draw_text(
        surface,
        &rect,
        text_job_draw,
        core::ptr::from_mut(&mut job).cast::<c_void>(),
    );
    if drawn != crate::gx::abi::GX_OK && job.result == 0 {
        job.result = 1;
    }
    job.result
}

/// `Draw(inText, inRectangle, inTarget)` without a bitmap font: the text clipped to the rectangle (`ge_rect`: a
/// `GERectangle`'s members, bottom, left, right, top; its edges floored).
///
/// # Safety
/// As [`ee_dx7r_draw_text`]; `ge_rect` points at four floats.
pub(crate) unsafe fn ee_dx7r_draw_text_clipped(text: Handle, ge_rect: *const [f32; 4], surface: *mut c_void) -> i32 {
    use ee_base::math::um::floor;
    let [bottom, left, right, top] = *ge_rect;
    let clip = TextRect { left: floor(left), top: floor(top), right: floor(right), bottom: floor(bottom) };
    ee_dx7r_draw_text(text, &clip, surface)
}
