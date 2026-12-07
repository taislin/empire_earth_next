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

    /// A vertex array call on vertex `i` with a pointer argument.
    ///
    /// # Safety
    /// `arg` points at what `op` reads or writes.
    unsafe fn vertex<T>(&self, op: EeGeBmpOp, i: usize, arg: *const T) -> isize {
        self.op(op, self.vertices, i as isize, arg as isize)
    }

    /// `SetOpacity(opacity, i)` on the vertex array.
    ///
    /// # Safety
    /// The primitive's vertex array is live.
    unsafe fn set_opacity(&self, i: usize, opacity: f32) {
        self.op(EeGeBmpOp::VertexSetOpacity, self.vertices, i as isize, opacity.to_bits() as isize);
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

    /// `GELine()`, `GEPoint()` or `GERhombus()`.
    ///
    /// # Safety
    /// `host` serves `owner` until `destroy`.
    pub unsafe fn create(host: EeGeBmpHostFn, owner: usize, kind: EeGePrimKind) -> *mut Self {
        let origin = Ge3DPoint::default();
        let normal = GeVector::new(0.0, 0.0, -1.0);
        let white = [1.0f32; 3];
        match kind {
            EeGePrimKind::Line => {
                let prim = Self::start(host, owner, 2, true);
                prim.vertex(EeGeBmpOp::VertexSetPoint, 0, &origin);
                prim.vertex(EeGeBmpOp::VertexSetPoint, 1, &origin);
                prim.vertex(EeGeBmpOp::VertexSetNormal, 0, &normal);
                prim.vertex(EeGeBmpOp::VertexSetNormal, 1, &normal);
                prim.vertex(EeGeBmpOp::VertexSetColor, 0, &white);
                prim.vertex(EeGeBmpOp::VertexSetColor, 1, &white);
                prim.set_opacity(0, 1.0);
                prim.set_opacity(1, 1.0);
                prim.vertex(EeGeBmpOp::VertexSetUv, 0, &[0.0f32, 0.0]);
                prim.vertex(EeGeBmpOp::VertexSetUv, 1, &[1.0f32, 1.0]);
                Box::into_raw(prim)
            }
            EeGePrimKind::Rhombus => {
                let mut prim = Self::start(host, owner, 4, false);
                for i in 0..4 {
                    prim.vertex(EeGeBmpOp::VertexSetPoint, i, &origin);
                }
                for i in 0..4 {
                    prim.vertex(EeGeBmpOp::VertexSetNormal, i, &normal);
                }
                for i in 0..4 {
                    prim.vertex(EeGeBmpOp::VertexSetColor, i, &white);
                }
                for i in 0..4 {
                    prim.set_opacity(i, 1.0);
                }
                prim.rotation = 0.0;
                prim.compute_rotation();
                Box::into_raw(prim)
            }
        }
    }

    /// `GELine(start, end, start colour, end colour, opacity)`.
    ///
    /// # Safety
    /// As `create`; the colours are three floats each.
    pub unsafe fn create_line(
        host: EeGeBmpHostFn,
        owner: usize,
        start: Ge2DPoint,
        end: Ge2DPoint,
        start_color: *const f32,
        end_color: *const f32,
        opacity: f32,
    ) -> *mut Self {
        let prim = Self::start(host, owner, 2, true);
        let start = Ge3DPoint { x: start.x, y: start.y, z: 0.0 };
        let end = Ge3DPoint { x: end.x, y: end.y, z: 0.0 };
        prim.vertex(EeGeBmpOp::VertexSetPoint, 0, &start);
        prim.vertex(EeGeBmpOp::VertexSetPoint, 1, &end);
        prim.vertex(EeGeBmpOp::VertexSetColor, 0, start_color);
        prim.vertex(EeGeBmpOp::VertexSetColor, 1, end_color);
        prim.set_opacity(0, opacity);
        prim.set_opacity(1, opacity);
        prim.vertex(EeGeBmpOp::VertexSetUv, 0, &[0.0f32, 0.0]);
        prim.vertex(EeGeBmpOp::VertexSetUv, 1, &[1.0f32, 1.0]);
        Box::into_raw(prim)
    }

    /// The destructors: the vertex array deleted, then every screen's texture released; the object freed.
    ///
    /// # Safety
    /// `p` is live; it is freed.
    pub unsafe fn destroy(p: *mut Self) {
        let prim = Box::from_raw(p);
        prim.op(EeGeBmpOp::VertexDelete, prim.vertices, 0, 0);
        for &texture in &prim.textures {
            if texture != 0 {
                prim.op(EeGeBmpOp::TexDereference, texture, 0, 0);
            }
        }
    }

    /// `SetTexture(texture, screen)` of a line or a point: the old one released, the new one referenced (the same
    /// texture too, as the original).
    ///
    /// # Safety
    /// `texture` is a texture or 0.
    pub unsafe fn set_texture(&mut self, texture: usize, screen: u32) {
        let Some(old) = self.textures.get(screen as usize).copied() else { return };
        if old != 0 {
            self.op(EeGeBmpOp::TexDereference, old, 0, 0);
        }
        self.textures[screen as usize] = texture;
        if texture != 0 {
            self.op(EeGeBmpOp::TexReference, texture, 0, 0);
        }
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
            self.vertex(EeGeBmpOp::VertexGetPoint, i, std::ptr::from_mut(&mut points[i]));
            points[i].x = c.x;
            points[i].y = c.y;
            self.vertex(EeGeBmpOp::VertexSetPoint, i, &points[i]);
        }
    }
}

/// The default constructors (`GELine()`, `GEPoint()`, `GERhombus()`).
///
/// # Safety
/// `host` serves `owner` until `ee_ge_prim_destroy`.
pub unsafe fn ee_ge_prim_new(host: EeGeBmpHostFn, owner: *mut c_void, kind: EeGePrimKind) -> *mut EeGePrim {
    EeGePrim::create(host, owner as usize, kind)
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
    EeGePrim::create_line(host, owner as usize, *start, *end, start_color.cast(), end_color.cast(), opacity)
}

/// The destructors.
///
/// # Safety
/// `p` is live (freed).
pub unsafe fn ee_ge_prim_destroy(p: *mut EeGePrim) {
    EeGePrim::destroy(p)
}

/// One vertex array call on vertex `i` (`op` one of the `Vertex*` operations with a pointer argument: the colours,
/// points, normals and texture coordinates the headers read and write).
///
/// # Safety
/// `p` is live; `arg` points at what `op` reads or writes.
pub unsafe fn ee_ge_prim_vertex(p: *mut EeGePrim, op: EeGeBmpOp, i: u32, arg: *mut c_void) {
    (*p).vertex(op, i as usize, arg);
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
    (*p).set_opacity(i as usize, opacity)
}

/// `SetStartPoint`/`SetEndPoint`/`SetPoint`: vertex `i` at (x, y, 0).
///
/// # Safety
/// `p` is live; `point` is valid.
pub unsafe fn ee_ge_prim_set_xy(p: *mut EeGePrim, i: u32, point: *const Ge2DPoint) {
    let point = Ge3DPoint { x: (*point).x, y: (*point).y, z: 0.0 };
    (*p).vertex(EeGeBmpOp::VertexSetPoint, i as usize, &point);
}

/// `GEPoint::GetPoint`: vertex `i`'s x and y.
///
/// # Safety
/// `p` is live; `out` is valid.
pub unsafe fn ee_ge_prim_xy(p: *mut EeGePrim, i: u32, out: *mut Ge2DPoint) {
    let mut point = Ge3DPoint::default();
    (*p).vertex(EeGeBmpOp::VertexGetPoint, i as usize, std::ptr::from_mut(&mut point));
    (*out).x = point.x;
    (*out).y = point.y;
}

/// `SetTexture(texture, screen)`.
///
/// # Safety
/// `p` is live; `texture` a texture or NULL.
pub unsafe fn ee_ge_prim_set_texture(p: *mut EeGePrim, texture: *mut c_void, screen: u32) {
    (*p).set_texture(texture as usize, screen)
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
        prim.vertex(EeGeBmpOp::VertexGetPoint, i, std::ptr::from_mut(point));
    }
    for (point, z) in points.iter_mut().zip(*z) {
        point.z = z;
    }
    for (i, point) in points.iter().enumerate() {
        prim.vertex(EeGeBmpOp::VertexSetPoint, i, point);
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
        prim.vertex(op, i, arg);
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
        prim.set_opacity(i, opacity);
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
