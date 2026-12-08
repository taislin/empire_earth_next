//! `extern "C"` for the rasterizer's draw paths: the thin forwarders in `Common/DX7Rasterizer Draw*.cpp` call the
//! `ee_dx7r_draw_*` functions with the rasterizer's object (`rastobj.rs`); the rasterizer's own steps (the lock, the
//! modes, the texture, the vertex buffer, the base's visibility tests and viewport) are calls on it. The GE objects a
//! draw reads (a model, its materials, sub-models and arrays, a texture's frame, a text and its font, a vertex
//! array's vertices) are read in place (ee_ge `cppobj.rs`, R4.3 part 17; the C++ `ee_dx7cpp_*` seam is gone) and
//! the text functions are the platform's (`platform/PlatFont.h`). `screen` is the screen index. The Host holds only raw pointers; every access is a short field read or write, never
//! held across a call into C++.
#![allow(clippy::missing_safety_doc, clippy::unnecessary_cast)]

use core::ffi::{c_char, c_void};

use crate::dx7::digest2d;
use crate::dx7::draw::*;
use crate::dx7::draw2d::{self, Draw2DHost, TextHost, TextInfo, TextRect};
use crate::dx7::gx::{device_light, yield_now, RawDevice, RawGx, RawHost};
use crate::dx7::rastobj::{EeDx7RastOp, EeDx7Rasterizer};
use crate::dx7::state::ScreenState;
use crate::dx7::vertex::Dx7StdColorVertex;
use crate::ge::bmpobj::{ee_ge_bmp_texture, ee_ge_bmp_vertices};
use crate::ge::cppobj;
use crate::ge::modobj::EeGeModel;
use crate::ge::prim::{ee_ge_prim_texture, ee_ge_prim_vertices, EeGePrim};
use crate::ge::rastobj::{ee_ge_rast_get, ee_ge_rast_ripple, EeGeRastVal};
use crate::ge::smallobj::{
    ee_ge_font_os, ee_ge_font_value, ee_ge_text_alignment, ee_ge_text_color, ee_ge_text_font, ee_ge_text_location,
    ee_ge_text_string, ee_ge_text_transparent, EeGeFont, EeGeFontValue, EeGeText,
};
use crate::ge::texobj_tex::{
    ee_ge_tex_corner, ee_ge_tex_frame_uv_size, ee_ge_tex_get, ee_ge_tex_stage, EeGeTexVal, EeGeTexture,
};
use crate::ge::tmobj::{ee_ge_tm_get, ee_ge_tm_get_f, EeGeTerrainMesh, EeGeTmVal};
use core::fmt::Write as _;
use ee_sim::terrain::TerrainField;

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

/// The Rust object of a C++ `GEModel*`.
///
/// # Safety
/// `model` is a live model.
unsafe fn model_obj(model: Handle) -> *mut EeGeModel {
    cppobj::counted(model as usize)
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
    let r = draw2d::draw_bitmap(&mut h, bitmap);
    if digest2d::enabled() {
        let texture = h.bitmap_texture(bitmap);
        let mut s = format!("bmp s{screen} r{r}");
        digest2d::vertices(&mut s, h.bitmap_vertices(bitmap), 4);
        digest2d::texture(&mut s, digest_texture(&mut h, texture));
        digest2d::command(&s);
    }
    r
}

/// The digest's view of a texture's frame (none for null).
fn digest_texture(h: &mut Host, texture: Handle) -> Option<(f32, [f32; 2], isize, isize)> {
    if texture.is_null() {
        return None;
    }
    let (size, corner) = h.texture_frame(texture);
    // SAFETY: a live texture
    let (frame, count) = unsafe {
        let t: *mut EeGeTexture = cppobj::counted(texture as usize);
        (ee_ge_tex_get(t, EeGeTexVal::Frame), ee_ge_tex_get(t, EeGeTexVal::FrameCount))
    };
    Some((size, corner, frame, count))
}

pub unsafe fn ee_dx7r_draw_lines(rast: *mut EeDx7Rasterizer, screen: u32, lines: Handle, count: u32) -> i32 {
    let mut h = Host::new(&mut *rast, screen);
    let r = draw2d::draw_lines(&mut h, lines, count);
    if digest2d::enabled() {
        let texture = h.line_texture(lines);
        let mut s = format!("lines s{screen} r{r} n{count}");
        for i in 0..count {
            digest2d::vertices(&mut s, h.line_vertices(lines, i), 2);
        }
        digest2d::texture(&mut s, digest_texture(&mut h, texture));
        digest2d::command(&s);
    }
    r
}

pub unsafe fn ee_dx7r_draw_rhombus(rast: *mut EeDx7Rasterizer, screen: u32, rhombus: Handle) -> i32 {
    let mut h = Host::new(&mut *rast, screen);
    let r = draw2d::draw_rhombus(&mut h, rhombus);
    if digest2d::enabled() {
        let mut s = format!("rhombus s{screen} r{r}");
        digest2d::vertices(&mut s, h.rhombus_vertices(rhombus), 4);
        digest2d::command(&s);
    }
    r
}

/// Gathers the computed ambient colour and active directional lights for the wgpu terrain pass (None with no
/// visible tile row).
pub unsafe fn ee_dx7r_light_terrain(
    rast: *mut EeDx7Rasterizer,
    screen: u32,
    mesh: *mut EeGeTerrainMesh,
    _terrain: &TerrainField,
) -> Option<crate::renderer::terrain::TerrainLights> {
    if ee_ge_tm_get(mesh, EeGeTmVal::VisibleTileRows) == 0 {
        return None;
    }
    let c = *crate::ge::rastobj::ee_ge_rast_color((&*rast).base(), true);
    let device = (&*rast).device_of(screen);
    let lights: Vec<_> =
        (0..8u32).filter(|&i| EeDx7Rasterizer::light_in_use(i as usize)).map(|i| device_light(device, i)).collect();
    Some(crate::renderer::terrain::TerrainLights::gather([c.red, c.green, c.blue], lights))
}

/// Advances the water ripple clock (`sWaterTime`) and returns the ripple parameters and updated clock for the wgpu
/// terrain/water passes.
pub unsafe fn ee_dx7r_transform_to_camera(
    rast: *mut EeDx7Rasterizer,
    mesh: *mut EeGeTerrainMesh,
    _terrain: &TerrainField,
    _viewport: *const c_void,
    scale: f32,
    water_only: bool,
    _orthographic: bool,
) -> (crate::renderer::terrain::Ripple, f32) {
    let mut r = [0.0f32; 3];
    ee_ge_rast_ripple((&*rast).base(), &mut r, false);
    let ripple = crate::renderer::terrain::Ripple { time_rate: r[0], water_height: r[1], terrain_height: r[2] };
    let visible_rows = ee_ge_tm_get(mesh, EeGeTmVal::VisibleTileRows);
    let water_pct = ee_ge_tm_get_f(mesh, EeGeTmVal::VisibleWaterPercentage);
    EeDx7Rasterizer::with_water_time(|water_time| {
        if visible_rows != 0 && !((ripple.time_rate == 0.0 || water_pct == 0.0) && water_only) {
            *water_time += scale * ripple.time_rate;
        }
        (ripple, *water_time)
    })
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
    if digest2d::enabled() {
        let bytes = core::slice::from_raw_parts(info.text.cast::<u8>(), info.length as usize);
        let mut s = format!(
            "text {:?} a{} t{} sh{}",
            String::from_utf8_lossy(bytes),
            info.alignment,
            info.transparent as u8,
            info.shadow_font as u8
        );
        digest2d::floats(&mut s, &[info.x, info.y]);
        digest2d::floats(&mut s, &info.foreground);
        digest2d::floats(&mut s, &info.background);
        let font = ee_ge_text_font(cppobj::plain(text as usize));
        let font: *mut EeGeFont = cppobj::counted(font as usize);
        let _ = write!(
            s,
            " font{} st{}",
            ee_ge_font_value(font, EeGeFontValue::Size),
            ee_ge_font_value(font, EeGeFontValue::Style)
        );
        match clip.as_ref() {
            Some(c) => {
                let _ = write!(s, " clip {} {} {} {}", c.left, c.top, c.right, c.bottom);
            }
            None => s.push_str(" clip -"),
        }
        let _ = write!(s, " -> {} {} {} {}", bounds.left, bounds.top, bounds.right, bounds.bottom);
        digest2d::command(&s);
    }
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

// ---- the new renderer's reads of dynamic models and GE screen state

/// A GE model's mesh key: its name, its sub-model indices from the root, its vertex, frame and polygon counts, and a
/// 64-bit content hash over its frame-0 vertices and LOD-0 indices so distinct models with identical node names and
/// counts (such as maple vs spruce tree variants) or per-unit coloured rings never collide.
///
/// # Safety
/// `model` is a live model.
pub unsafe fn ge_mesh_key(model: Handle, path: &[u32]) -> crate::renderer::models::MeshKey {
    use crate::geval::vertarr::{EeGePolygonArray, EeGeVertexArray};
    use crate::renderer::models::MeshHasher;
    let m = &*model_obj(model);
    let name = m.name_handle();
    let mut hasher = MeshHasher::default();
    for c in m.center() {
        hasher.write_f32(c);
    }
    hasher.write_u32(m.lod_count());
    hasher.write_u32(m.material_count());
    let va = m.vertex_array_handle(0);
    if va != 0 {
        let arr = &*core::ptr::with_exposed_provenance::<cppobj::CppArray>(va);
        match arr.rust.cast::<EeGeVertexArray>().as_ref() {
            Some(EeGeVertexArray::Standard(a)) => {
                hasher.write_u32(0);
                for v in a.vertices() {
                    hasher.write_f32(v.x);
                    hasher.write_f32(v.y);
                    hasher.write_f32(v.z);
                    hasher.write_f32(v.nx);
                    hasher.write_f32(v.ny);
                    hasher.write_f32(v.nz);
                    hasher.write_f32(v.tu);
                    hasher.write_f32(v.tv);
                }
            }
            Some(EeGeVertexArray::Color(a)) => {
                hasher.write_u32(1);
                for v in a.vertices() {
                    hasher.write_f32(v.x);
                    hasher.write_f32(v.y);
                    hasher.write_f32(v.z);
                    hasher.write_f32(v.nx);
                    hasher.write_f32(v.ny);
                    hasher.write_f32(v.nz);
                    hasher.write_u32(v.color);
                    hasher.write_f32(v.tu);
                    hasher.write_f32(v.tv);
                }
            }
            None => {}
        }
    }
    let pa = m.polygon_array_handle(0);
    if pa != 0 {
        let arr = &*core::ptr::with_exposed_provenance::<cppobj::CppArray>(pa);
        if let Some(a) = arr.rust.cast::<EeGePolygonArray>().as_ref() {
            for &idx in a.0.indices() {
                hasher.write_u16(idx);
            }
        }
    }
    crate::renderer::models::MeshKey {
        name: if name == 0 { Vec::new() } else { cppobj::ustr(name).text_bytes().to_vec() },
        path: path.to_vec(),
        vertices: m.vertex_count(),
        frames: m.frame_count(),
        polygons: m.polygon_count(),
        content_hash: hasher.finish(),
    }
}

/// A GE model's mesh: every frame's vertex array (standard ones white, as the classic's copy), every level of
/// detail's polygon array.
///
/// # Safety
/// `model` is a live model.
pub unsafe fn ge_mesh_data(model: Handle) -> crate::renderer::models::MeshData {
    use crate::geval::vertarr::{EeGePolygonArray, EeGeVertexArray};
    use crate::renderer::models::{MeshData, ModelVertex};
    let m = &*model_obj(model);
    let vertex_count = m.vertex_count();
    let frame_count = m.frame_count();
    let lod_count = m.lod_count();
    let mut data = MeshData { vertex_count, frame_count, ..MeshData::default() };
    for frame in 0..frame_count {
        let array = m.vertex_array_handle(frame);
        let rust = if array == 0 {
            None
        } else {
            let arr = &*core::ptr::with_exposed_provenance::<cppobj::CppArray>(array);
            arr.rust.cast::<EeGeVertexArray>().as_ref()
        };
        let mut vertices: Vec<ModelVertex> = match rust {
            Some(EeGeVertexArray::Standard(a)) => a
                .vertices()
                .iter()
                .map(|v| ModelVertex {
                    position: [v.x, v.y, v.z],
                    normal: [v.nx, v.ny, v.nz],
                    color: 0xffff_ffff,
                    uv: [v.tu, v.tv],
                })
                .collect(),
            Some(EeGeVertexArray::Color(a)) => a
                .vertices()
                .iter()
                .map(|v| ModelVertex {
                    position: [v.x, v.y, v.z],
                    normal: [v.nx, v.ny, v.nz],
                    color: v.color,
                    uv: [v.tu, v.tv],
                })
                .collect(),
            None => Vec::new(),
        };
        vertices.resize(vertex_count as usize, ModelVertex::default());
        data.vertices.extend(vertices);
    }
    for lod in 0..lod_count {
        let array = m.polygon_array_handle(lod);
        let start = data.indices.len() as u32;
        if array != 0 {
            let arr = &*core::ptr::with_exposed_provenance::<cppobj::CppArray>(array);
            if let Some(a) = arr.rust.cast::<EeGePolygonArray>().as_ref() {
                data.indices.extend_from_slice(a.0.indices());
            }
        }
        data.lods.push(start..data.indices.len() as u32);
    }
    data
}

/// The units' scene's state now (what the classic model draw would draw in): GE's screen state (lighting, colour
/// source, fog, blending, depth, alpha test), the device's ambient (its bytes) and lights in use, the culling and the
/// viewport's depth range. When `texture` is non-zero, also returns that texture's stage settings
/// `(mip_map_bias, address_mode, color_mode, alpha_mode)`.
///
/// # Safety
/// `rast` is live; `screen` is one of its screens; `texture` (if non-zero) is a live `GETexture`.
pub unsafe fn ge_model_state(
    rast: *mut EeDx7Rasterizer,
    screen: u32,
    texture: usize,
) -> (
    crate::renderer::models::ModelState,
    (f32, crate::renderer::models::AddressMode, crate::renderer::models::StageOp, crate::renderer::models::StageOp),
) {
    use crate::renderer::models::{AddressMode, Blend, Compare, Depth, Lighting, ModelLight, ModelState, StageOp};
    let r = &*rast;
    let s = &*r.ge_record(screen);
    let lighting = (s.lighting != 0).then(|| {
        let c = *crate::ge::rastobj::ee_ge_rast_color(r.base(), true);
        let byte = |v: f32| crate::geval::vertarr::float_to_long(v * 255.0).clamp(0, 255) as f32 / 255.0;
        let device = r.device_of(screen);
        let lights = (0..8u32)
            .filter(|&i| EeDx7Rasterizer::light_in_use(i as usize))
            .map(|i| super::gx::device_light_specular(device, i))
            .filter(|&(kind, diffuse, specular, _)| {
                kind == crate::renderer::terrain::LIGHT_DIRECTIONAL && (diffuse != [0.0; 3] || specular != [0.0; 3])
            })
            .map(|(_, diffuse, specular, d)| ModelLight { diffuse, specular, to_light: [-d[0], -d[1], -d[2]] })
            .collect();
        Lighting { ambient: [byte(c.red), byte(c.green), byte(c.blue)], lights }
    });
    let fog = (s.fog_state == 1).then(|| crate::renderer::terrain::Fog {
        start: s.fog.start,
        end: s.fog.end,
        color: [s.fog.color.red, s.fog.color.green, s.fog.color.blue].map(|c| (c * 255.0) as i32 as u8),
    });
    let blend = match (s.blend_source, s.blend_destination) {
        (4, 5) => Blend::Alpha,
        (1, 1) => Blend::Add,
        (a, b) => Blend::Other(a, b),
    };
    let v = s.viewport;
    let state = ModelState {
        lighting,
        vertex_color: s.shading_color_source != 0,
        fog,
        blend,
        depth: Depth::from_ge(s.z_buffer, s.z_compare, (v.near_depth, v.far_depth)),
        alpha_test: (s.alpha_testing != 0).then(|| {
            (Compare::from_ge(s.alpha_testing_compare_state), (s.alpha_testing_ref_value * 255.0) as i32 as f32)
        }),
        culling: ee_ge_rast_get(r.base(), EeGeRastVal::Culling) as u32,
        color_key: s.color_keying != 0,
        specular: s.specular != 0,
    };
    let stage = if texture == 0 {
        (0.0, AddressMode::Wrap, StageOp::Modulate, StageOp::Modulate)
    } else {
        let st = &*ee_ge_tex_stage(cppobj::counted::<EeGeTexture>(texture));
        (
            st.mip_map_bias.clamp(-16.0, 15.99),
            AddressMode::from_ge(st.texture_addressing_mode),
            StageOp::from_ge(st.color_mode),
            StageOp::from_ge(st.alpha_mode),
        )
    };
    (state, stage)
}
