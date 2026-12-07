//! `GEBitmap` as a whole Rust object (R4.3, ninth part): a textured quad's location, frame size, rotation, scales,
//! vertex array and per-screen textures, with every method of GEBitmap.cpp (the constructor's quad, the destructor's
//! releases, the corners, the stretched coordinates, the flips, the per-vertex colours, opacities, depths and texture
//! coordinates, `SetTexture`) and the header's accessors.
//!
//! As `modobj.rs`: the C++ `GEBitmap` stays the type the UI, the renderer and the fonts use; its methods are one-line
//! forwarders and its only member is this object. Every call the original made on another object (the rasterizer,
//! the vertex array, the textures) is one host operation (`EeGeBmpOp`, `GEBitmap::Host`), in the original's order.
//! Floats cross the host as their bits. The corners and the stretch are `bitmap.rs`'s.

use std::ffi::c_void;

use crate::ge::bitmap;
use crate::ge::cppobj;
use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeRectangle, GeVector};

/// The calls a bitmap makes on other objects. `obj` is the object called; `a`, `b` as each says.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeBmpOp {
    /// `GERasterizer::GetActiveRasterizer()`.
    RasterActive = 1,
    /// `obj->GetScreenCount()`.
    RasterScreenCount,
    /// `obj->CreateVertexArray(a, b)`.
    RasterVertexArray,
    /// `delete (GEVertexArray*)obj`.
    VertexDelete,
    /// `obj->GetColor(*(GEColor*)b, a)`.
    VertexGetColor,
    /// `obj->SetColor(*(const GEColor*)b, a)`.
    VertexSetColor,
    /// `obj->GetPoint(*(GE3DPoint*)b, a)`.
    VertexGetPoint,
    /// `obj->SetPoint(*(const GE3DPoint*)b, a)`.
    VertexSetPoint,
    /// `obj->SetNormal(*(const GEVector*)b, a)`.
    VertexSetNormal,
    /// `obj->GetOpacity(a)`, as its bits.
    VertexGetOpacity,
    /// `obj->SetOpacity(b's bits, a)`.
    VertexSetOpacity,
    /// `obj->GetTextureCoordinate(*(GETextureCoordinate*)b, a)`.
    VertexGetUv,
    /// `obj->SetTextureCoordinate(*(const GETextureCoordinate*)b, a)`.
    VertexSetUv,
    /// `obj->Reference()` (a texture).
    TexReference,
    /// `obj->Dereference()` (GETexture's own).
    TexDereference,
    /// `obj->GetFrameWidth()`, as its bits.
    TexFrameWidth,
    /// `obj->GetFrameHeight()`, as its bits.
    TexFrameHeight,
    /// `obj->GetWidth()`.
    TexWidth,
    /// `obj->GetHeight()`.
    TexHeight,
    /// `obj->GetNumMipLevelsToDrop()`.
    TexDropLevels,
    /// `obj->CopyFrom(*(const GEVertexArray*)b)` (a rhombus's assignment, `prim.rs`).
    VertexCopyFrom,
}

/// A vertex array's call (`EeGeBmpOp::VertexGetColor` .. `VertexSetUv`, `VertexCopyFrom`) on the C++ array's Rust
/// array (`vertarr.rs`), as the C++ class's members make it; None for any other operation or an array without one
/// (the tests' handles), which the host answers. The bitmaps' and the primitives' (`prim.rs`) calls come here first.
///
/// # Safety
/// `obj` is the operation's array: a live C++ `GEVertexArray` (or a handle of at least [`cppobj::CppArray`]'s size
/// whose Rust array is NULL); `b` as `EeGeBmpOp` describes.
#[allow(clippy::unnecessary_cast)] // c_ulong is u64 on LP64
pub(crate) unsafe fn vertex_op(op: EeGeBmpOp, obj: usize, a: isize, b: isize) -> Option<isize> {
    use crate::ge::vertarr::{self as va, EeGeVaField as F};
    use EeGeBmpOp as O;
    let vertex = matches!(
        op,
        O::VertexGetColor
            | O::VertexSetColor
            | O::VertexGetPoint
            | O::VertexSetPoint
            | O::VertexSetNormal
            | O::VertexGetOpacity
            | O::VertexSetOpacity
            | O::VertexGetUv
            | O::VertexSetUv
            | O::VertexCopyFrom
    );
    if !vertex || obj == 0 {
        return None;
    }
    let rust = (*(obj as *const cppobj::CppArray)).rust.cast::<va::EeGeVertexArray>();
    if rust.is_null() {
        return None;
    }
    let (i, value) = (a as u32, b as *mut f32);
    match op {
        O::VertexGetColor => va::ee_ge_va_get(&*rust, F::Color, i, std::slice::from_raw_parts_mut(value, 3)),
        O::VertexSetColor => va::ee_ge_va_set(&mut *rust, F::Color, i, std::slice::from_raw_parts(value, 3)),
        O::VertexGetPoint => va::ee_ge_va_get(&*rust, F::Point, i, std::slice::from_raw_parts_mut(value, 3)),
        O::VertexSetPoint => va::ee_ge_va_set(&mut *rust, F::Point, i, std::slice::from_raw_parts(value, 3)),
        O::VertexSetNormal => va::ee_ge_va_set(&mut *rust, F::Normal, i, std::slice::from_raw_parts(value, 3)),
        O::VertexGetOpacity => {
            let mut opacity = [0.0f32];
            va::ee_ge_va_get(&*rust, F::Opacity, i, &mut opacity);
            return Some(opacity[0].to_bits() as isize);
        }
        O::VertexSetOpacity => va::ee_ge_va_set(&mut *rust, F::Opacity, i, &[f32::from_bits(b as u32)]),
        O::VertexGetUv => va::ee_ge_va_get(&*rust, F::Uv, i, std::slice::from_raw_parts_mut(value, 2)),
        O::VertexSetUv => va::ee_ge_va_set(&mut *rust, F::Uv, i, std::slice::from_raw_parts(value, 2)),
        _ => {
            let from = (*(b as *const cppobj::CppArray)).rust.cast::<va::EeGeVertexArray>();
            va::ee_ge_va_copy_from(&mut *rust, &*from);
        }
    }
    Some(0)
}

/// The bitmaps' and primitives' calls that are one call or read of a Rust object: the active rasterizer and its screen
/// count (a `GERasterizer`'s first member is its Rust object), a texture's `Reference()` and dropped MIP levels (read
/// in place: `cppobj.rs`). Made here rather than through the C++ host (a test's fake host answers them instead).
///
/// # Safety
/// The operation's objects are as `EeGeBmpOp` describes.
pub(crate) unsafe fn direct_op(op: EeGeBmpOp, obj: usize) -> Option<isize> {
    if cfg!(test) {
        return None;
    }
    use crate::ge::rastobj::{ee_ge_rast_active, ee_ge_rast_get, EeGeRastVal, EeGeRasterizer};
    use crate::ge::texobj_tex::{ee_ge_tex_frame_uv_size, ee_ge_tex_get, EeGeTexVal, EeGeTexture};
    Some(match op {
        EeGeBmpOp::RasterActive => ee_ge_rast_active() as isize,
        EeGeBmpOp::RasterScreenCount => ee_ge_rast_get(cppobj::plain::<EeGeRasterizer>(obj), EeGeRastVal::ScreenCount),
        EeGeBmpOp::TexReference => {
            cppobj::reference(obj);
            0
        }
        EeGeBmpOp::TexDropLevels => {
            ee_ge_tex_get(cppobj::counted::<EeGeTexture>(obj), EeGeTexVal::NumMipLevelsToDrop) as u32 as isize
        }
        // a texture's logical size (its surface's) and its frame's (the frame surface's times the UV size)
        EeGeBmpOp::TexWidth | EeGeBmpOp::TexHeight => {
            let surface = ee_ge_tex_get(cppobj::counted::<EeGeTexture>(obj), EeGeTexVal::Surface) as usize;
            cppobj::surface_logical_size(surface, op == EeGeBmpOp::TexHeight) as isize
        }
        EeGeBmpOp::TexFrameWidth | EeGeBmpOp::TexFrameHeight => {
            let tex = cppobj::counted::<EeGeTexture>(obj);
            let surface = ee_ge_tex_get(tex, EeGeTexVal::FrameSurface) as usize;
            let size = cppobj::surface_logical_size(surface, op == EeGeBmpOp::TexFrameHeight) as f32;
            (size * ee_ge_tex_frame_uv_size(tex)).to_bits() as isize
        }
        _ => return None,
    })
}

/// The host: `owner` is the C++ bitmap of the object calling.
pub type EeGeBmpHostFn = unsafe fn(owner: *mut c_void, op: EeGeBmpOp, obj: *mut c_void, a: isize, b: isize) -> isize;

/// A float of the header's accessors (`ee_ge_bmp_getf`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeBmpFloat {
    /// `mRotation`.
    Rotation = 1,
    /// `mXScale`.
    XScale,
    /// `mYScale`.
    YScale,
    /// `GetWidth()`: `mXScale * mWidth`.
    Width,
    /// `GetHeight()`: `mYScale * mHeight`.
    Height,
}

/// The texture coordinates of a flip or the constructor, per vertex.
type Uvs = [[f32; 2]; 4];
const UVS_PLAIN: Uvs = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
const UVS_FLIP_HORIZONTALLY: Uvs = [[1.0, 0.0], [0.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
const UVS_FLIP_VERTICALLY: Uvs = [[0.0, 1.0], [1.0, 1.0], [0.0, 0.0], [1.0, 0.0]];

/// The bitmap.
pub struct EeGeBitmap {
    host: EeGeBmpHostFn,
    /// The C++ bitmap (`this`).
    owner: usize,
    location: Ge2DPoint,
    vertices: usize,
    /// `mTextures`, one per screen of the rasterizer at construction.
    textures: Vec<usize>,
    height: f32,
    width: f32,
    rotation: f32,
    x_scale: f32,
    y_scale: f32,
}

impl EeGeBitmap {
    /// A host call made by this bitmap.
    ///
    /// # Safety
    /// The operation's arguments are as `EeGeBmpOp` describes.
    unsafe fn op(&self, op: EeGeBmpOp, obj: usize, a: isize, b: isize) -> isize {
        if let Some(r) = vertex_op(op, obj, a, b) {
            return r;
        }
        if let Some(r) = direct_op(op, obj) {
            return r;
        }
        (self.host)(self.owner as *mut c_void, op, obj as *mut c_void, a, b)
    }

    /// The destructor: the vertex array deleted, every screen's texture released; the object freed.
    ///
    /// # Safety
    /// `p` is live; it is freed.
    pub unsafe fn destroy(p: *mut Self) {
        let mut bmp = Box::from_raw(p);
        if bmp.vertices != 0 {
            bmp.op(EeGeBmpOp::VertexDelete, bmp.vertices, 0, 0);
            bmp.vertices = 0;
        }
        for i in 0..bmp.textures.len() {
            let texture = bmp.textures[i];
            if texture != 0 {
                bmp.op(EeGeBmpOp::TexDereference, texture, 0, 0);
            }
        }
    }

    /// `ComputeRotation`: the four corners from the location, frame size, scales and rotation, into the vertices'
    /// x and y (their z kept).
    ///
    /// # Safety
    /// The bitmap's vertex array is live.
    pub unsafe fn compute_rotation(&self) {
        let corners =
            bitmap::bitmap_corners(self.location, self.width, self.height, self.x_scale, self.y_scale, self.rotation);
        for (i, c) in corners.iter().enumerate() {
            let mut point = Ge3DPoint::default();
            self.op(EeGeBmpOp::VertexGetPoint, self.vertices, i as isize, std::ptr::from_mut(&mut point) as isize);
            point.x = c.x;
            point.y = c.y;
            self.op(EeGeBmpOp::VertexSetPoint, self.vertices, i as isize, std::ptr::from_ref(&point) as isize);
        }
    }

    /// The texture coordinates of the four vertices in vertex order.
    ///
    /// # Safety
    /// The bitmap's vertex array is live.
    unsafe fn set_uvs(&self, uvs: &Uvs) {
        for (i, uv) in uvs.iter().enumerate() {
            self.op(EeGeBmpOp::VertexSetUv, self.vertices, i as isize, uv.as_ptr() as isize);
        }
    }

    /// The four vertices' points (`GetLocationPerVertex`, `GetZPerVertex`).
    ///
    /// # Safety
    /// The bitmap's vertex array is live.
    unsafe fn points(&self) -> [Ge3DPoint; 4] {
        let mut points = [Ge3DPoint::default(); 4];
        for (i, point) in points.iter_mut().enumerate() {
            self.op(EeGeBmpOp::VertexGetPoint, self.vertices, i as isize, std::ptr::from_mut(point) as isize);
        }
        points
    }
}

/// Four out (or in) pointers in vertex order: top left, top right, then the original's third and fourth.
pub type EeGeBmpQuad = [*mut c_void; 4];

/// `GEBitmap()`.
///
/// # Safety
/// `host` serves `owner` until `crate::ge::bmpobj::EeGeBitmap::destroy`.
pub unsafe fn ee_ge_bmp_new(host: EeGeBmpHostFn, owner: *mut c_void) -> *mut EeGeBitmap {
    let mut bmp = Box::new(EeGeBitmap {
        host,
        owner: owner as usize,
        location: Ge2DPoint::default(),
        vertices: 0,
        textures: Vec::new(),
        height: 0.0,
        width: 0.0,
        rotation: 0.0,
        x_scale: 1.0,
        y_scale: 1.0,
    });
    let rasterizer = bmp.op(EeGeBmpOp::RasterActive, 0, 0, 0) as usize;
    let screens = bmp.op(EeGeBmpOp::RasterScreenCount, rasterizer, 0, 0) as u32;
    bmp.textures = vec![0; screens as usize];
    let vertices = bmp.op(EeGeBmpOp::RasterVertexArray, rasterizer, 1, 4) as usize;
    bmp.vertices = vertices;
    let point = Ge3DPoint::default();
    for i in 0..4 {
        bmp.op(EeGeBmpOp::VertexSetPoint, vertices, i, std::ptr::from_ref(&point) as isize);
    }
    let normal = GeVector::new(0.0, 0.0, -1.0);
    for i in 0..4 {
        bmp.op(EeGeBmpOp::VertexSetNormal, vertices, i, std::ptr::from_ref(&normal) as isize);
    }
    let white = [1.0f32; 3];
    for i in 0..4 {
        bmp.op(EeGeBmpOp::VertexSetColor, vertices, i, std::ptr::from_ref(&white) as isize);
    }
    for i in 0..4 {
        bmp.op(EeGeBmpOp::VertexSetOpacity, vertices, i, 1.0f32.to_bits() as isize);
    }
    bmp.set_uvs(&UVS_PLAIN);
    bmp.compute_rotation();
    Box::into_raw(bmp)
}

/// `ComputeStretchedCoordsAndScale(texture, source, destination, screen)`.
///
/// # Safety
/// `p` is live; the rectangles are valid.
pub unsafe fn ee_ge_bmp_stretch(
    p: *mut EeGeBitmap,
    texture: *const GeRectangle,
    source: *const GeRectangle,
    destination: *const GeRectangle,
    screen: u32,
) {
    let b = &mut *p;
    let t = b.textures.get(screen as usize).copied().unwrap_or(0);
    let width = b.op(EeGeBmpOp::TexWidth, t, 0, 0) as u32;
    let height = b.op(EeGeBmpOp::TexHeight, t, 0, 0) as u32;
    let drop = b.op(EeGeBmpOp::TexDropLevels, t, 0, 0) as u32;
    let s = bitmap::stretched_coords(&*texture, &*source, &*destination, width, height, drop);
    b.set_uvs(&s.uv);
    ee_ge_bmp_set_xy_scale(p, s.x_scale, s.y_scale);
}

/// `FlipHorizontally` (`vertical` false) or `FlipVertically`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_flip(p: *mut EeGeBitmap, vertical: bool) {
    (*p).set_uvs(if vertical { &UVS_FLIP_VERTICALLY } else { &UVS_FLIP_HORIZONTALLY })
}

/// `GetColorPerVertex` (`out` four `GEColor*`).
///
/// # Safety
/// `p` is live; the outputs are valid.
pub unsafe fn ee_ge_bmp_colors(p: *mut EeGeBitmap, out: *const EeGeBmpQuad) {
    let b = &*p;
    for (i, o) in (*out).iter().enumerate() {
        b.op(EeGeBmpOp::VertexGetColor, b.vertices, i as isize, *o as isize);
    }
}

/// `SetColorPerVertex` (`colors` four `const GEColor*`; `SetColor` passes one four times).
///
/// # Safety
/// `p` is live; the inputs are valid.
pub unsafe fn ee_ge_bmp_set_colors(p: *mut EeGeBitmap, colors: *const EeGeBmpQuad) {
    let b = &*p;
    for (i, c) in (*colors).iter().enumerate() {
        b.op(EeGeBmpOp::VertexSetColor, b.vertices, i as isize, *c as isize);
    }
}

/// A per-vertex member of `GEBitmap` over its four corners (`ee_ge_bmp_quad`'s `call`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeBmpQuadCall {
    /// `GetColorPerVertex` (`GEColor*`).
    Colors = 1,
    /// `SetColorPerVertex` (`const GEColor*`).
    SetColors,
    /// `GetOpacityPerVertex` (`float*`).
    Opacities,
    /// `GetTextureCoordinatesPerVertex` (`GETextureCoordinate*`).
    Uvs,
    /// `SetTextureCoordinates` (`GETextureCoordinate*`).
    SetUvs,
}

/// `GEBitmap`'s per-vertex member `call` on the corners `a` (top left), `b` (top right), `c` (bottom right) and `d`
/// (bottom left): the quad functions' calls.
///
/// # Safety
/// `p` is live; the corners are valid for what `call` reads or writes.
pub unsafe fn ee_ge_bmp_quad(
    p: *mut EeGeBitmap,
    call: EeGeBmpQuadCall,
    a: *const c_void,
    b: *const c_void,
    c: *const c_void,
    d: *const c_void,
) {
    let q: EeGeBmpQuad = [a.cast_mut(), b.cast_mut(), c.cast_mut(), d.cast_mut()];
    match call {
        EeGeBmpQuadCall::Colors => ee_ge_bmp_colors(p, &q),
        EeGeBmpQuadCall::SetColors => ee_ge_bmp_set_colors(p, &q),
        EeGeBmpQuadCall::Opacities => ee_ge_bmp_opacities(p, &q),
        EeGeBmpQuadCall::Uvs => ee_ge_bmp_uvs(p, &q),
        EeGeBmpQuadCall::SetUvs => ee_ge_bmp_set_uvs(p, &q),
    }
}

/// `SetOpacityPerVertex(a, b, c, d)`, or with `z` `SetZPerVertex(a, b, c, d)`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_set_values(p: *mut EeGeBitmap, z: bool, a: f32, b: f32, c: f32, d: f32) {
    if z {
        ee_ge_bmp_set_depths(p, &[a, b, c, d]);
    } else {
        ee_ge_bmp_set_opacities(p, &[a, b, c, d]);
    }
}

/// `GetLocationPerVertex` (`out` four `GE2DPoint*`): the four points read, then their x and y written.
///
/// # Safety
/// `p` is live; the outputs are valid.
pub unsafe fn ee_ge_bmp_locations(p: *mut EeGeBitmap, out: *const EeGeBmpQuad) {
    let points = (*p).points();
    for (o, point) in (*out).iter().zip(points) {
        *(*o).cast::<Ge2DPoint>() = Ge2DPoint { x: point.x, y: point.y };
    }
}

/// `GetZPerVertex` (`out` four `float*`).
///
/// # Safety
/// `p` is live; the outputs are valid.
pub unsafe fn ee_ge_bmp_depths(p: *mut EeGeBitmap, out: *const EeGeBmpQuad) {
    let points = (*p).points();
    for (o, point) in (*out).iter().zip(points) {
        *(*o).cast::<f32>() = point.z;
    }
}

/// `GetOpacityPerVertex` (`out` four `float*`).
///
/// # Safety
/// `p` is live; the outputs are valid.
pub unsafe fn ee_ge_bmp_opacities(p: *mut EeGeBitmap, out: *const EeGeBmpQuad) {
    let b = &*p;
    for (i, o) in (*out).iter().enumerate() {
        *(*o).cast::<f32>() = f32::from_bits(b.op(EeGeBmpOp::VertexGetOpacity, b.vertices, i as isize, 0) as u32);
    }
}

/// `SetOpacityPerVertex` (`SetOpacity` passes one four times).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_set_opacities(p: *mut EeGeBitmap, opacities: *const [f32; 4]) {
    let b = &*p;
    for (i, o) in (*opacities).iter().enumerate() {
        b.op(EeGeBmpOp::VertexSetOpacity, b.vertices, i as isize, o.to_bits() as isize);
    }
}

/// `GetTextureCoordinatesPerVertex` (`out` four `GETextureCoordinate*`).
///
/// # Safety
/// `p` is live; the outputs are valid.
pub unsafe fn ee_ge_bmp_uvs(p: *mut EeGeBitmap, out: *const EeGeBmpQuad) {
    let b = &*p;
    for (i, o) in (*out).iter().enumerate() {
        b.op(EeGeBmpOp::VertexGetUv, b.vertices, i as isize, *o as isize);
    }
}

/// `SetTextureCoordinates` (`uvs` four `GETextureCoordinate*`).
///
/// # Safety
/// `p` is live; the inputs are valid.
pub unsafe fn ee_ge_bmp_set_uvs(p: *mut EeGeBitmap, uvs: *const EeGeBmpQuad) {
    let b = &*p;
    for (i, uv) in (*uvs).iter().enumerate() {
        b.op(EeGeBmpOp::VertexSetUv, b.vertices, i as isize, *uv as isize);
    }
}

/// `SetZPerVertex` (`SetZ` passes one four times).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_set_depths(p: *mut EeGeBitmap, z: *const [f32; 4]) {
    let b = &*p;
    let mut points = b.points();
    for (point, z) in points.iter_mut().zip(*z) {
        point.z = z;
    }
    for (i, point) in points.iter().enumerate() {
        b.op(EeGeBmpOp::VertexSetPoint, b.vertices, i as isize, std::ptr::from_ref(point) as isize);
    }
}

/// `SetLocation` (the header's).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_set_location(p: *mut EeGeBitmap, location: *const Ge2DPoint) {
    let b = &mut *p;
    b.location = *location;
    b.compute_rotation();
}

/// `SetRotation`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_set_rotation(p: *mut EeGeBitmap, rotation: f32) {
    let b = &mut *p;
    b.rotation = rotation;
    b.compute_rotation();
}

/// `SetXYScale` (the header's; `SetScale` passes one twice).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_set_xy_scale(p: *mut EeGeBitmap, x: f32, y: f32) {
    let b = &mut *p;
    b.x_scale = x;
    b.y_scale = y;
    b.compute_rotation();
}

/// `SetTexture(texture, screen)`.
///
/// # Safety
/// `p` is live; `texture` a texture or NULL.
pub unsafe fn ee_ge_bmp_set_texture(p: *mut EeGeBitmap, texture: *mut c_void, screen: u32) {
    let b = &mut *p;
    let texture = texture as usize;
    let Some(old) = b.textures.get(screen as usize).copied() else { return };
    if old == texture {
        return;
    }
    if old != 0 {
        b.op(EeGeBmpOp::TexDereference, old, 0, 0);
    }
    b.textures[screen as usize] = texture;
    if texture != 0 {
        b.op(EeGeBmpOp::TexReference, texture, 0, 0);
        b.height = f32::from_bits(b.op(EeGeBmpOp::TexFrameHeight, texture, 0, 0) as u32);
        b.width = f32::from_bits(b.op(EeGeBmpOp::TexFrameWidth, texture, 0, 0) as u32);
    }
    b.compute_rotation();
}

/// A float of the header's accessors.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_getf(p: *mut EeGeBitmap, field: EeGeBmpFloat) -> f32 {
    let b = &*p;
    match field {
        EeGeBmpFloat::Rotation => b.rotation,
        EeGeBmpFloat::XScale => b.x_scale,
        EeGeBmpFloat::YScale => b.y_scale,
        EeGeBmpFloat::Width => b.x_scale * b.width,
        EeGeBmpFloat::Height => b.y_scale * b.height,
    }
}

/// `GetLocation()`: the location inside the object.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_location(p: *mut EeGeBitmap) -> *const Ge2DPoint {
    &(*p).location
}

/// `GetTexture(screen)` (NULL past the screens: the original read past its array).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_texture(p: *mut EeGeBitmap, screen: u32) -> *mut c_void {
    (&*p).textures.get(screen as usize).copied().unwrap_or(0) as *mut c_void
}

/// `GetVertexArray()`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_bmp_vertices(p: *mut EeGeBitmap) -> *mut c_void {
    (*p).vertices as *mut c_void
}

#[cfg(test)]
#[path = "bmpobj_tests.rs"]
mod tests;
