//! `GELine`, `GEPoint` and `GERhombus` as one whole Rust object (R4.3, fifteenth part): a primitive of one, two or
//! four vertices in a rasterizer vertex array, the per-screen textures of a line and a point, and a rhombus's
//! rectangle and rotation, with every method of GELine.cpp, GEPoint.cpp and GERhombus.cpp (the constructors' vertices,
//! the destructors' releases, `SetTexture`, `ComputeRotation`) and the headers' per-vertex members.
//!
//! As `bmpobj.rs`: the C++ classes stay the types the UI, the HUD and the renderer use (`GELine` arrays are drawn as
//! arrays); their only member is this object and their methods are one-line forwarders. Every call the originals made
//! on another object (the rasterizer, the vertex array, the textures) is one operation of the bitmap's host
//! (`EeGeBmpOp`, `GEVertexHost`), in the original's order. The rhombus's corners are `bitmap.rs`'s.

use std::ffi::c_void;

use crate::ge::bitmap;
use crate::ge::bmpobj::EeGeBmpHostFn;
pub use crate::ge::bmpobj::EeGeBmpOp;
use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeRectangle, GeVector};

/// Which class a default constructor builds.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGePrimKind {
    /// `GELine()`: two white opaque vertices at the origin facing -z, texture coordinates (0, 0) and (1, 1).
    Line = 1,
    /// `GERhombus()`: four white opaque vertices facing -z, an empty rectangle, no rotation.
    Rhombus = 3,
}

/// The primitive.
pub struct EeGePrim {
    host: EeGeBmpHostFn,
    /// The C++ object (`this`).
    owner: usize,
    /// `mVertices`.
    vertices: usize,
    /// `mTextures`, one per screen of the rasterizer at construction (empty for a rhombus).
    textures: Vec<usize>,
    /// A rhombus's `mRectangle`.
    rectangle: GeRectangle,
    /// A rhombus's `mRotation`.
    rotation: f32,
}

impl EeGePrim {
    /// A host call made by this primitive.
    ///
    /// # Safety
    /// The operation's arguments are as `EeGeBmpOp` describes.
    unsafe fn op(&self, op: EeGeBmpOp, obj: usize, a: isize, b: isize) -> isize {
        if let Some(r) = crate::ge::bmpobj::vertex_op(op, obj, a, b) {
            return r;
        }
        if let Some(r) = crate::ge::bmpobj::direct_op(op, obj) {
            return r;
        }
        (self.host)(self.owner as *mut c_void, op, obj as *mut c_void, a, b)
    }

    /// The object, its screens' texture slots (a line and a point) and its vertex array of `count` coloured vertices
    /// from the active rasterizer, in the constructors' order.
    ///
    /// # Safety
    /// `host` serves `owner` from now on.
    unsafe fn start(host: EeGeBmpHostFn, owner: usize, count: isize, textured: bool) -> Box<Self> {
        let mut prim = Box::new(Self {
            host,
            owner,
            vertices: 0,
            textures: Vec::new(),
            rectangle: GeRectangle::default(),
            rotation: 0.0,
        });
        let rasterizer = prim.op(EeGeBmpOp::RasterActive, 0, 0, 0) as usize;
        if textured {
            let screens = prim.op(EeGeBmpOp::RasterScreenCount, rasterizer, 0, 0) as u32;
            prim.textures = vec![0; screens as usize];
        }
        prim.vertices = prim.op(EeGeBmpOp::RasterVertexArray, rasterizer, 1, count) as usize;
        prim
    }

    /// A rhombus's `ComputeRotation`: the corners from the rectangle and rotation into the vertices' x and y (their
    /// z kept).
    ///
    /// # Safety
    /// The primitive's vertex array is live.
    pub unsafe fn compute_rotation(&self) {
        let corners = bitmap::rhombus_corners(&self.rectangle, self.rotation);
        let mut points = [Ge3DPoint::default(); 4];
        for (i, c) in corners.iter().enumerate() {
            self.op(EeGeBmpOp::VertexGetPoint, self.vertices, i as isize, std::ptr::from_mut(&mut points[i]) as isize);
            points[i].x = c.x;
            points[i].y = c.y;
            self.op(EeGeBmpOp::VertexSetPoint, self.vertices, i as isize, std::ptr::from_ref(&points[i]) as isize);
        }
    }
}

/// The default constructors (`GELine()`, `GEPoint()`, `GERhombus()`).
///
/// # Safety
/// `host` serves `owner` until `ee_ge_prim_destroy`.
pub unsafe fn ee_ge_prim_new(host: EeGeBmpHostFn, owner: *mut c_void, kind: EeGePrimKind) -> *mut EeGePrim {
    let owner = owner as usize;
    let origin = Ge3DPoint::default();
    let normal = GeVector::new(0.0, 0.0, -1.0);
    let white = [1.0f32; 3];
    match kind {
        EeGePrimKind::Line => {
            let prim = EeGePrim::start(host, owner, 2, true);
            prim.op(EeGeBmpOp::VertexSetPoint, prim.vertices, 0, std::ptr::from_ref(&origin) as isize);
            prim.op(EeGeBmpOp::VertexSetPoint, prim.vertices, 1, std::ptr::from_ref(&origin) as isize);
            prim.op(EeGeBmpOp::VertexSetNormal, prim.vertices, 0, std::ptr::from_ref(&normal) as isize);
            prim.op(EeGeBmpOp::VertexSetNormal, prim.vertices, 1, std::ptr::from_ref(&normal) as isize);
            prim.op(EeGeBmpOp::VertexSetColor, prim.vertices, 0, std::ptr::from_ref(&white) as isize);
            prim.op(EeGeBmpOp::VertexSetColor, prim.vertices, 1, std::ptr::from_ref(&white) as isize);
            prim.op(EeGeBmpOp::VertexSetOpacity, prim.vertices, 0, 1.0f32.to_bits() as isize);
            prim.op(EeGeBmpOp::VertexSetOpacity, prim.vertices, 1, 1.0f32.to_bits() as isize);
            prim.op(EeGeBmpOp::VertexSetUv, prim.vertices, 0, std::ptr::from_ref(&[0.0f32, 0.0]) as isize);
            prim.op(EeGeBmpOp::VertexSetUv, prim.vertices, 1, std::ptr::from_ref(&[1.0f32, 1.0]) as isize);
            Box::into_raw(prim)
        }
        EeGePrimKind::Rhombus => {
            let mut prim = EeGePrim::start(host, owner, 4, false);
            for i in 0..4 {
                prim.op(EeGeBmpOp::VertexSetPoint, prim.vertices, i, std::ptr::from_ref(&origin) as isize);
            }
            for i in 0..4 {
                prim.op(EeGeBmpOp::VertexSetNormal, prim.vertices, i, std::ptr::from_ref(&normal) as isize);
            }
            for i in 0..4 {
                prim.op(EeGeBmpOp::VertexSetColor, prim.vertices, i, std::ptr::from_ref(&white) as isize);
            }
            for i in 0..4 {
                prim.op(EeGeBmpOp::VertexSetOpacity, prim.vertices, i, 1.0f32.to_bits() as isize);
            }
            prim.rotation = 0.0;
            prim.compute_rotation();
            Box::into_raw(prim)
        }
    }
}

/// `GELine(start, end, start colour, end colour, opacity)` (the colours as `const GEColor*`).
///
/// # Safety
/// As `ee_ge_prim_new`; the pointers are valid.
pub unsafe fn ee_ge_prim_new_line(
    host: EeGeBmpHostFn,
    owner: *mut c_void,
    start: *const Ge2DPoint,
    end: *const Ge2DPoint,
    start_color: *const c_void,
    end_color: *const c_void,
    opacity: f32,
) -> *mut EeGePrim {
    let prim = EeGePrim::start(host, owner as usize, 2, true);
    let start = Ge3DPoint { x: (*start).x, y: (*start).y, z: 0.0 };
    let end = Ge3DPoint { x: (*end).x, y: (*end).y, z: 0.0 };
    prim.op(EeGeBmpOp::VertexSetPoint, prim.vertices, 0, std::ptr::from_ref(&start) as isize);
    prim.op(EeGeBmpOp::VertexSetPoint, prim.vertices, 1, std::ptr::from_ref(&end) as isize);
    prim.op(EeGeBmpOp::VertexSetColor, prim.vertices, 0, start_color as isize);
    prim.op(EeGeBmpOp::VertexSetColor, prim.vertices, 1, end_color as isize);
    prim.op(EeGeBmpOp::VertexSetOpacity, prim.vertices, 0, opacity.to_bits() as isize);
    prim.op(EeGeBmpOp::VertexSetOpacity, prim.vertices, 1, opacity.to_bits() as isize);
    prim.op(EeGeBmpOp::VertexSetUv, prim.vertices, 0, std::ptr::from_ref(&[0.0f32, 0.0]) as isize);
    prim.op(EeGeBmpOp::VertexSetUv, prim.vertices, 1, std::ptr::from_ref(&[1.0f32, 1.0]) as isize);
    Box::into_raw(prim)
}

/// The destructors.
///
/// # Safety
/// `p` is live (freed).
pub unsafe fn ee_ge_prim_destroy(p: *mut EeGePrim) {
    let prim = Box::from_raw(p);
    prim.op(EeGeBmpOp::VertexDelete, prim.vertices, 0, 0);
    for &texture in &prim.textures {
        if texture != 0 {
            prim.op(EeGeBmpOp::TexDereference, texture, 0, 0);
        }
    }
}

/// One vertex array call on vertex `i` (`op` one of the `Vertex*` operations with a pointer argument: the colours,
/// points, normals and texture coordinates the headers read and write).
///
/// # Safety
/// `p` is live; `arg` points at what `op` reads or writes.
pub unsafe fn ee_ge_prim_vertex(p: *mut EeGePrim, op: EeGeBmpOp, i: u32, arg: *mut c_void) {
    let prim = &*p;
    prim.op(op, prim.vertices, i as isize, arg as isize);
}

/// `GetOpacity(i)` of the vertex array.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_prim_opacity(p: *mut EeGePrim, i: u32) -> f32 {
    let prim = &*p;
    f32::from_bits(prim.op(EeGeBmpOp::VertexGetOpacity, prim.vertices, i as isize, 0) as u32)
}

/// `SetOpacity(opacity, i)` of the vertex array.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_prim_set_opacity(p: *mut EeGePrim, i: u32, opacity: f32) {
    let prim = &*p;
    prim.op(EeGeBmpOp::VertexSetOpacity, prim.vertices, i as isize, opacity.to_bits() as isize);
}

/// `SetStartPoint`/`SetEndPoint`/`SetPoint`: vertex `i` at (x, y, 0).
///
/// # Safety
/// `p` is live; `point` is valid.
pub unsafe fn ee_ge_prim_set_xy(p: *mut EeGePrim, i: u32, point: *const Ge2DPoint) {
    let prim = &*p;
    let point = Ge3DPoint { x: (*point).x, y: (*point).y, z: 0.0 };
    prim.op(EeGeBmpOp::VertexSetPoint, prim.vertices, i as isize, std::ptr::from_ref(&point) as isize);
}

/// `GEPoint::GetPoint`: vertex `i`'s x and y.
///
/// # Safety
/// `p` is live; `out` is valid.
pub unsafe fn ee_ge_prim_xy(p: *mut EeGePrim, i: u32, out: *mut Ge2DPoint) {
    let prim = &*p;
    let mut point = Ge3DPoint::default();
    prim.op(EeGeBmpOp::VertexGetPoint, prim.vertices, i as isize, std::ptr::from_mut(&mut point) as isize);
    (*out).x = point.x;
    (*out).y = point.y;
}

/// `SetTexture(texture, screen)`.
///
/// # Safety
/// `p` is live; `texture` a texture or NULL.
pub unsafe fn ee_ge_prim_set_texture(p: *mut EeGePrim, texture: *mut c_void, screen: u32) {
    let prim = &mut *p;
    let texture = texture as usize;
    let Some(old) = prim.textures.get(screen as usize).copied() else { return };
    if old != 0 {
        prim.op(EeGeBmpOp::TexDereference, old, 0, 0);
    }
    prim.textures[screen as usize] = texture;
    if texture != 0 {
        prim.op(EeGeBmpOp::TexReference, texture, 0, 0);
    }
}

/// `GetTexture(screen)` (NULL past the screens: the original read past its array).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_prim_texture(p: *const EeGePrim, screen: u32) -> *mut c_void {
    (&*p).textures.get(screen as usize).copied().unwrap_or(0) as *mut c_void
}

/// `GetVertexArray()`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_prim_vertices(p: *const EeGePrim) -> *mut c_void {
    (*p).vertices as *mut c_void
}

/// A rhombus's `GetRectangle()`: the rectangle inside the object.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_prim_rectangle(p: *const EeGePrim) -> *const GeRectangle {
    &(*p).rectangle
}

/// A rhombus's `SetRectangle` (`rectangle` set) or `SetRotation` (`rectangle` NULL), then `ComputeRotation`.
///
/// # Safety
/// `p` is live; `rectangle` is valid or NULL.
pub unsafe fn ee_ge_prim_place(p: *mut EeGePrim, rectangle: *const GeRectangle, rotation: f32) {
    let prim = &mut *p;
    if rectangle.is_null() {
        prim.rotation = rotation;
    } else {
        prim.rectangle = *rectangle;
    }
    prim.compute_rotation();
}

/// A rhombus's `SetZPerVertex` (`SetZ` passes one four times): the four points read, their depths set, written back.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_prim_set_depths(p: *mut EeGePrim, z: *const [f32; 4]) {
    let prim = &*p;
    let mut points = [Ge3DPoint::default(); 4];
    for (i, point) in points.iter_mut().enumerate() {
        prim.op(EeGeBmpOp::VertexGetPoint, prim.vertices, i as isize, std::ptr::from_mut(point) as isize);
    }
    for (point, z) in points.iter_mut().zip(*z) {
        point.z = z;
    }
    for (i, point) in points.iter().enumerate() {
        prim.op(EeGeBmpOp::VertexSetPoint, prim.vertices, i as isize, std::ptr::from_ref(point) as isize);
    }
}

/// A rhombus's or a line's per-vertex member: `op` (`VertexGetColor`, `VertexSetColor`, `VertexGetUv`, `VertexSetUv`)
/// on the vertices 0, 1, 2 and 3 with `a`, `b`, `c` and `d`, up to the first NULL (a line's two).
///
/// # Safety
/// `p` is live; the pointers before the first NULL are valid for `op`.
pub unsafe fn ee_ge_prim_vertices4(
    p: *mut EeGePrim,
    op: EeGeBmpOp,
    a: *const c_void,
    b: *const c_void,
    c: *const c_void,
    d: *const c_void,
) {
    let prim = &*p;
    for (i, arg) in [a, b, c, d].into_iter().take_while(|v| !v.is_null()).enumerate() {
        prim.op(op, prim.vertices, i as isize, arg as isize);
    }
}

/// `GetOpacityPerVertex`: vertex 0's, 1's, 2's and 3's opacity into `a`, `b`, `c` and `d`, up to the first NULL.
///
/// # Safety
/// `p` is live; the pointers before the first NULL are valid for writes.
pub unsafe fn ee_ge_prim_opacities(p: *mut EeGePrim, a: *mut f32, b: *mut f32, c: *mut f32, d: *mut f32) {
    for (i, out) in [a, b, c, d].into_iter().take_while(|v| !v.is_null()).enumerate() {
        *out = ee_ge_prim_opacity(p, i as u32);
    }
}

/// `SetOpacityPerVertex`: the first `count` of `a`, `b`, `c`, `d` to the vertices 0.. in turn.
///
/// # Safety
/// `p` is live with at least `count` vertices.
pub unsafe fn ee_ge_prim_set_opacities(p: *mut EeGePrim, count: u32, a: f32, b: f32, c: f32, d: f32) {
    let prim = &*p;
    for (i, opacity) in [a, b, c, d].into_iter().take(count as usize).enumerate() {
        prim.op(EeGeBmpOp::VertexSetOpacity, prim.vertices, i as isize, opacity.to_bits() as isize);
    }
}

/// A rhombus's `operator=`: the vertices copied (`CopyFrom`), then the rectangle and the rotation.
///
/// # Safety
/// `p` and `from` are live rhombi.
pub unsafe fn ee_ge_prim_assign(p: *mut EeGePrim, from: *const EeGePrim) {
    let prim = &mut *p;
    let from = &*from;
    prim.op(EeGeBmpOp::VertexCopyFrom, prim.vertices, 0, from.vertices as isize);
    prim.rectangle = from.rectangle;
    prim.rotation = from.rotation;
}

#[cfg(test)]
#[path = "prim_tests.rs"]
mod tests;
