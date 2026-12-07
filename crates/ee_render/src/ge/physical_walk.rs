//! `GEPhysicalModel`'s walks (`GEPhysicalModel.cpp`): a line against a placed model and its sub-models (bounding
//! sphere, box, triangles: 0x10020e84), a model scaled per axis against this placed model (0x10021404) and this
//! placed model against another model (bounding spheres, boxes, triangle boxes at a reduced LOD: 0x1002179e).
//!
//! The models stay C++ (`GEModel` with its materials, LODs, sub-models and the vertex and polygon arrays behind
//! virtuals): the walks read them through [`Models`], which the C++ fills with a callback table
//! ([`EeGePhysicalModels`]) over `GEModel*` handles. Units test projectile lines against target models with these
//! (`EEUnitClass.cpp`), so this is simulation code (RUST_PLAN 2.1): the C++'s `f32` operations in its order, its
//! `unsigned long` index arithmetic (done by the C++ callbacks where it indexes), its `max`/`min` macros, the
//! distance written exactly where the C++ wrote its reference.

use std::ffi::c_void;

use crate::ge::cppobj;
use crate::ge::modobj::{ee_ge_mod_get, ee_ge_mod_ptr, EeGeModPtr, EeGeModVal, EeGeModel};
use crate::ge::physical::{line_hits_triangle, triangle_box};
use crate::ge::smallobj::{ee_ge_mat_get, EeGeMat, EeGeMatField};
use ee_base::math::types::{Ge3DLine, Ge3DPoint, GeBoundingBox, GeTransformation};
use ee_base::math::um::lrintf;

/// `kLODFraction` (0x10097b78).
const LOD_FRACTION: f32 = 0.2;

/// A material's ranges at one LOD: `GetVertexStartingIndex()`, `GetPolygonStartingIndex(lod)`,
/// `GetPolygonRangeLength(lod)`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GePhysicalMaterial {
    pub vertex_start: u32,
    pub polygon_start: u32,
    pub polygon_length: u32,
}

/// What the walks read of a model (`GEModel`'s accessors).
pub trait Models {
    type M: Copy;
    fn is_null(&self, m: Self::M) -> bool;
    fn has_parent(&self, m: Self::M) -> bool;
    fn internal_transform(&self, m: Self::M, frame: u32) -> GeTransformation;
    fn center(&self, m: Self::M) -> Ge3DPoint;
    fn radius(&self, m: Self::M, frame: u32) -> f32;
    fn bbox(&self, m: Self::M, frame: u32) -> GeBoundingBox;
    fn material_count(&self, m: Self::M) -> u32;
    fn material(&self, m: Self::M, index: u32, lod: u32) -> GePhysicalMaterial;
    /// The three corners of polygon `polygon` of LOD `lod` in frame `frame`'s vertex array (the polygon array's
    /// vertex indices plus `vertex_start`, as the C++ adds them).
    fn triangle(&self, m: Self::M, frame: u32, lod: u32, polygon: u32, vertex_start: u32) -> [Ge3DPoint; 3];
    fn sub_model_count(&self, m: Self::M) -> u32;
    fn sub_model(&self, m: Self::M, index: u32) -> Self::M;
    fn lod_count(&self, m: Self::M) -> u32;
    /// `GetPolygonCount(lod)`: the materials' range lengths summed.
    fn polygon_count(&self, m: Self::M, lod: u32) -> u32;
    /// The scaled walk's exact retry: a `GEPhysicalModel(model, location, scale)` at `frame` asked
    /// `Intersects(line, lod, distance, true)`. The C++ builds that placed model (it references and releases the
    /// model, which may reach its manager), so it stays a call into the host.
    #[allow(clippy::too_many_arguments)]
    fn retry_line(
        &self,
        location: &GeTransformation,
        model: Self::M,
        frame: u32,
        scale: f32,
        line: &Ge3DLine,
        lod: u32,
    ) -> bool;
}

/// The placed model the walks run on (`this`): location, model, scale, frame.
#[derive(Clone, Copy, Debug)]
pub struct Placed<M> {
    pub location: GeTransformation,
    pub model: M,
    pub scale: f32,
    pub frame: u32,
}

fn nonzero(v: f32) -> bool {
    v < -0.0001 || v > 0.0001
}

/// `location x internal(frame)`, then for a top model (no parent) scaled by `scale` (unless 1) with the location's
/// translation put back.
fn placed_transform<A: Models>(
    a: &A,
    location: &GeTransformation,
    model: A::M,
    frame: u32,
    scale: (f32, f32, f32),
) -> GeTransformation {
    let mut t = location.compose(&a.internal_transform(model, frame));
    if !a.has_parent(model) && (scale.0 != 1.0 || scale.1 != 1.0 || scale.2 != 1.0) {
        t.scale(scale.0, scale.1, scale.2);
        for i in 0..3 {
            t.m[i][3] = location.m[i][3];
        }
    }
    t
}

/// `Intersects(location, model, frame, line, lod, distance, exact)` with `scale` the placed model's: the bounding
/// sphere, then (LOD > 0) the box, then (LOD > 1) every triangle of LOD 0; then the sub-models until a hit. With
/// `exact` each hit must lie on the segment (0..1). `distance` is written where the C++ wrote its reference.
#[allow(clippy::too_many_arguments)]
pub fn line_walk<A: Models>(
    a: &A,
    scale: f32,
    location: &GeTransformation,
    model: A::M,
    frame: u32,
    line: &Ge3DLine,
    lod: u32,
    distance: &mut f32,
    exact: bool,
) -> bool {
    let mut result = false;
    if !nonzero(scale) || a.is_null(model) {
        return result;
    }
    let transform = placed_transform(a, location, model, frame, (scale, scale, scale));
    let center = transform.apply_point(a.center(model));
    match line.intersects_point(center, a.radius(model, frame) * scale) {
        Some(d) => {
            *distance = d;
            result = true;
        }
        None => result = false,
    }
    if exact {
        result = result && *distance >= 0.0 && *distance <= 1.0;
    }
    if result && lod > 0 {
        let b = a.bbox(model, frame).transform(&transform);
        let (hit, d) = b.intersects_line(line);
        *distance = d;
        result = hit;
        if exact {
            result = result && *distance >= 0.0 && *distance <= 1.0;
        }
        if result && lod > 1 {
            result = false;
            let count = a.material_count(model);
            let mut i: u32 = 0;
            while i < count && !result {
                let mat = a.material(model, i, 0);
                let end = mat.polygon_start.wrapping_add(mat.polygon_length);
                let mut j = mat.polygon_start;
                while j < end && !result {
                    let [p1, p2, p3] = a.triangle(model, frame, 0, j, mat.vertex_start);
                    let (hit, d) = line_hits_triangle(
                        line,
                        transform.apply_point(p1),
                        transform.apply_point(p2),
                        transform.apply_point(p3),
                        exact,
                    );
                    if let Some(d) = d {
                        *distance = d;
                    }
                    result = hit;
                    j = j.wrapping_add(1);
                }
                i = i.wrapping_add(1);
            }
        }
    }
    let subs = a.sub_model_count(model);
    let mut k: u32 = 0;
    while k < subs && !result {
        result = line_walk(a, scale, &transform, a.sub_model(model, k), frame, line, lod, distance, exact);
        k = k.wrapping_add(1);
    }
    result
}

/// `max` and `min` (the Windows macros the C++ expands): `a > b ? a : b`, `a < b ? a : b`.
fn max_macro(a: f32, b: f32) -> f32 {
    if a > b {
        a
    } else {
        b
    }
}
fn min_macro(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

/// `Intersects(location, model, frame, line, exact, lod, x, y, z)`: `model` at `location`, scaled per axis, against
/// the placed model `this` (its inverse built from the scaled transform, the largest scale as the other's sphere
/// scale), then its sub-models; a top model with no hit in exact mode retries as a line test at the smallest scale.
#[allow(clippy::too_many_arguments)]
pub fn scaled_walk<A: Models>(
    a: &A,
    this: &Placed<A::M>,
    location: &GeTransformation,
    model: A::M,
    frame: u32,
    line: &Ge3DLine,
    exact: bool,
    lod: u32,
    x: f32,
    y: f32,
    z: f32,
) -> bool {
    let subs = a.sub_model_count(model);
    let mut result = false;
    if nonzero(this.scale) && nonzero(x) && nonzero(y) && nonzero(z) {
        let t = placed_transform(a, location, model, frame, (x, y, z));
        let ix = 1.0 / (x * x);
        let iy = 1.0 / (y * y);
        let iz = 1.0 / (z * z);
        let mut inverse = GeTransformation::default();
        inverse.m[0] = [t.m[0][0] * ix, t.m[1][0] * iy, t.m[2][0] * iz, 0.0];
        inverse.m[1] = [t.m[0][1] * ix, t.m[1][1] * iy, t.m[2][1] * iz, 0.0];
        inverse.m[2] = [t.m[0][2] * ix, t.m[1][2] * iy, t.m[2][2] * iz, 0.0];
        inverse.m[3] = [0.0, 0.0, 0.0, 1.0];
        let origin = inverse.apply_point(Ge3DPoint::new(-t.m[0][3], -t.m[1][3], -t.m[2][3]));
        inverse.m[0][3] = origin.x;
        inverse.m[1][3] = origin.y;
        inverse.m[2][3] = origin.z;
        let maximum = max_macro(x, y);
        result =
            model_walk(a, this, &this.location, this.model, &t, &inverse, max_macro(maximum, z), model, frame, lod);
        let mut i: u32 = 0;
        while !result && i < subs {
            result = scaled_walk(a, this, &t, a.sub_model(model, i), frame, line, exact, lod, x, y, z);
            i = i.wrapping_add(1);
        }
    }
    if result || !exact || a.has_parent(model) {
        return result;
    }
    let mut s = x;
    s = min_macro(y, s);
    s = min_macro(z, s);
    if nonzero(s) {
        result = a.retry_line(location, model, frame, s, line, lod);
    }
    result
}

/// The LOD the triangle-box test reads: 80 % of the LOD count (`UMFloatToLong`), the last when that is the count,
/// then down while it has fewer than 50 polygons.
fn reduced_lod<A: Models>(a: &A, m: A::M) -> u32 {
    let count = a.lod_count(m);
    let mut lod = lrintf((1.0f32 - LOD_FRACTION) * count as f32) as u32;
    if lod == count {
        lod = count.wrapping_sub(1);
    }
    while lod > 0 && a.polygon_count(m, lod) < 50 {
        lod -= 1;
    }
    lod
}

/// `Intersects(location, model, otherLocation, otherInverse, scale, otherModel, frame, lod)`: this placed model's
/// `model` (at this model's frame and scale) against `other` (at `other_frame`, sphere scale `other_scale`): the
/// bounding spheres, then (LOD > 0) this box in the other's space against the other's box, then (LOD > 1) every
/// triangle's box at the reduced LODs against the other's triangle boxes (computed during the first triangle);
/// then this model's sub-models until a hit.
#[allow(clippy::too_many_arguments)]
pub fn model_walk<A: Models>(
    a: &A,
    this: &Placed<A::M>,
    location: &GeTransformation,
    model: A::M,
    other_location: &GeTransformation,
    other_inverse: &GeTransformation,
    other_scale: f32,
    other: A::M,
    other_frame: u32,
    lod: u32,
) -> bool {
    let subs = a.sub_model_count(model);
    let mut first = true;
    let mut result;
    let frame = this.frame;
    let transform = placed_transform(a, location, model, frame, (this.scale, this.scale, this.scale));
    let relative = other_inverse.compose(&transform);
    let radius = a.radius(model, frame) * this.scale;
    let point = transform.apply_point(a.center(model));
    let mut distance = a.radius(other, other_frame) * other_scale;
    let other_point = other_location.apply_point(a.center(other));
    distance = distance + radius;
    if point.distance_to_squared(other_point) > distance * distance {
        result = false;
    } else {
        result = true;
        if lod > 0 {
            let b = a.bbox(model, frame).transform(&relative);
            result = a.bbox(other, other_frame).intersects(&b);
            if result && lod > 1 {
                let this_lod = reduced_lod(a, model);
                let other_lod = reduced_lod(a, other);
                let mut boxes: Vec<Vec<GeBoundingBox>> = Vec::new();
                result = false;
                let count = a.material_count(model);
                let mut i: u32 = 0;
                while i < count && !result {
                    let mat = a.material(model, i, this_lod);
                    let end = mat.polygon_start.wrapping_add(mat.polygon_length);
                    let mut j = mat.polygon_start;
                    while j < end && !result {
                        let [p1, p2, p3] = a.triangle(model, frame, this_lod, j, mat.vertex_start);
                        let tri =
                            triangle_box(relative.apply_point(p1), relative.apply_point(p2), relative.apply_point(p3));
                        let other_count = a.material_count(other);
                        if first {
                            boxes.resize(other_count as usize, Vec::new());
                        }
                        result = false;
                        let mut k: u32 = 0;
                        while k < other_count && !result {
                            let om = a.material(other, k, other_lod);
                            let other_end = om.polygon_start.wrapping_add(om.polygon_length);
                            if first {
                                boxes[k as usize].resize(om.polygon_length as usize, GeBoundingBox::default());
                            }
                            let mut l = om.polygon_start;
                            while l < other_end && !result {
                                let slot = l.wrapping_sub(om.polygon_start) as usize;
                                if first {
                                    let [q1, q2, q3] = a.triangle(other, other_frame, other_lod, l, om.vertex_start);
                                    boxes[k as usize][slot] = triangle_box(q1, q2, q3);
                                }
                                result = boxes[k as usize][slot].intersects(&tri);
                                l = l.wrapping_add(1);
                            }
                            k = k.wrapping_add(1);
                        }
                        first = false;
                        j = j.wrapping_add(1);
                    }
                    i = i.wrapping_add(1);
                }
            }
        }
    }
    let mut m: u32 = 0;
    while !result && m < subs {
        result = model_walk(
            a,
            this,
            &transform,
            a.sub_model(model, m),
            other_location,
            other_inverse,
            other_scale,
            other,
            other_frame,
            lod,
        );
        m = m.wrapping_add(1);
    }
    result
}

// ---- the game's models: read in place over `GEModel*` handles ----

/// Opaque marker passed by callers that still hold `*const EeGePhysicalModels` from [`ee_ge_physical_table`].
#[derive(Clone, Copy)]
pub struct EeGePhysicalModels {
    _private: u8,
}

/// The model's Rust object (`GEModel*` handles: `cppobj.rs`).
///
/// # Safety
/// `model` is a live `GEModel`.
unsafe fn model_obj(model: *const c_void) -> *mut EeGeModel {
    // SAFETY: the caller's contract
    unsafe { cppobj::counted(model as usize) }
}

/// Element `i` of one of the model's arrays (the header's inline indexing).
///
/// # Safety
/// `model` is live and its array holds an `i`.
unsafe fn element<T: Copy>(model: *const c_void, which: EeGeModPtr, i: u32) -> T {
    // SAFETY: the caller's contract
    unsafe { *(ee_ge_mod_ptr(model_obj(model), which) as *const T).add(i as usize) }
}

/// Direct [`Models`] implementation over live `GEModel*` handles in Rust.
pub(crate) struct GameModels;

// SAFETY (every method): the callers pass live `GEModel*` handles.
impl Models for GameModels {
    type M = *const c_void;
    fn is_null(&self, m: Self::M) -> bool {
        m.is_null()
    }
    fn has_parent(&self, m: Self::M) -> bool {
        unsafe { ee_ge_mod_get(model_obj(m), EeGeModVal::Parent) != 0 }
    }
    fn internal_transform(&self, m: Self::M, frame: u32) -> GeTransformation {
        unsafe { element(m, EeGeModPtr::InternalTransforms, frame) }
    }
    fn center(&self, m: Self::M) -> Ge3DPoint {
        unsafe { element(m, EeGeModPtr::Center, 0) }
    }
    fn radius(&self, m: Self::M, frame: u32) -> f32 {
        unsafe { element(m, EeGeModPtr::BoundingRadii, frame) }
    }
    fn bbox(&self, m: Self::M, frame: u32) -> GeBoundingBox {
        unsafe { element(m, EeGeModPtr::BoundingBoxes, frame) }
    }
    fn material_count(&self, m: Self::M) -> u32 {
        unsafe { ee_ge_mod_get(model_obj(m), EeGeModVal::MaterialCount) as u32 }
    }
    fn material(&self, m: Self::M, index: u32, lod: u32) -> GePhysicalMaterial {
        unsafe {
            let mat: *mut EeGeMat = cppobj::counted(element::<usize>(m, EeGeModPtr::Materials, index));
            GePhysicalMaterial {
                vertex_start: ee_ge_mat_get(mat, EeGeMatField::VertexStart, 0),
                polygon_start: ee_ge_mat_get(mat, EeGeMatField::PolygonStart, lod),
                polygon_length: ee_ge_mat_get(mat, EeGeMatField::PolygonLength, lod),
            }
        }
    }
    fn triangle(&self, m: Self::M, frame: u32, lod: u32, polygon: u32, vertex_start: u32) -> [Ge3DPoint; 3] {
        let mut out = [Ge3DPoint::default(); 3];
        unsafe { crate::ge::modobj::ee_ge_mod_triangle(m, frame, lod, polygon, vertex_start, out.as_mut_ptr()) };
        out
    }
    fn sub_model_count(&self, m: Self::M) -> u32 {
        unsafe { ee_ge_mod_get(model_obj(m), EeGeModVal::SubModelCount) as u32 }
    }
    fn sub_model(&self, m: Self::M, index: u32) -> Self::M {
        unsafe { element::<usize>(m, EeGeModPtr::SubModels, index) as *const c_void }
    }
    fn lod_count(&self, m: Self::M) -> u32 {
        unsafe { ee_ge_mod_get(model_obj(m), EeGeModVal::LodCount) as u32 }
    }
    fn polygon_count(&self, m: Self::M, lod: u32) -> u32 {
        unsafe { (*model_obj(m)).polygon_count_at(lod) }
    }
    fn retry_line(
        &self,
        location: &GeTransformation,
        model: Self::M,
        frame: u32,
        scale: f32,
        line: &Ge3DLine,
        lod: u32,
    ) -> bool {
        use crate::ge::modobj::ee_ge_pm_set_model;
        let mut placed: *mut c_void = std::ptr::null_mut();
        let mut distance = 0.0f32;
        unsafe {
            ee_ge_pm_set_model(&mut placed, model as *mut c_void);
            let hit = line_walk(&GameModels, scale, location, placed, frame, line, lod, &mut distance, true);
            ee_ge_pm_set_model(&mut placed, std::ptr::null_mut());
            hit
        }
    }
}

/// `GEPhysicalModel::Intersects(location, model, frame, line, lod, distance, exact)`; `scale` is the placed model's.
///
/// # Safety
/// `model` is a live `GEModel*` or null; the other pointers are valid.
#[allow(clippy::too_many_arguments)]
pub unsafe fn ee_ge_physical_line_walk(
    _table: *const EeGePhysicalModels,
    scale: f32,
    location: *const GeTransformation,
    model: *const c_void,
    frame: u32,
    line: *const Ge3DLine,
    lod: u32,
    distance: *mut f32,
    exact: bool,
) -> bool {
    // SAFETY: the function's contract
    unsafe {
        let location = *location;
        let line = *line;
        let mut d = *distance;
        let hit = line_walk(&GameModels, scale, &location, model, frame, &line, lod, &mut d, exact);
        *distance = d;
        hit
    }
}

/// `GEPhysicalModel::Intersects(location, model, frame, line, exact, lod, x, y, z)` on the placed model
/// (`this_location`, `this_model`, `this_scale`, `this_frame`).
///
/// # Safety
/// As `ee_ge_physical_line_walk`; `model` and `this_model` are live `GEModel*`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn ee_ge_physical_scaled_walk(
    _table: *const EeGePhysicalModels,
    this_location: *const GeTransformation,
    this_model: *const c_void,
    this_scale: f32,
    this_frame: u32,
    location: *const GeTransformation,
    model: *const c_void,
    frame: u32,
    line: *const Ge3DLine,
    exact: bool,
    lod: u32,
    x: f32,
    y: f32,
    z: f32,
) -> bool {
    // SAFETY: the function's contract
    unsafe {
        let this = Placed { location: *this_location, model: this_model, scale: this_scale, frame: this_frame };
        let (location, line) = (*location, *line);
        scaled_walk(&GameModels, &this, &location, model, frame, &line, exact, lod, x, y, z)
    }
}

static GAME_TABLE: EeGePhysicalModels = EeGePhysicalModels { _private: 0 };

/// The game's table of the walks over C++ models (`GEPhysicalModel`'s walks, the unit picker's: ee_gfx
/// pick_walk.rs).
pub fn ee_ge_physical_table() -> *const EeGePhysicalModels {
    &GAME_TABLE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_macros_keep_their_operand_order() {
        // `a > b ? a : b`: a NaN on either side picks the second operand, as the C++ macro does
        assert_eq!(max_macro(2.0, 1.0), 2.0);
        assert_eq!(max_macro(1.0, 2.0), 2.0);
        assert!(max_macro(1.0, f32::NAN).is_nan());
        assert_eq!(max_macro(f32::NAN, 1.0), 1.0);
        assert_eq!(min_macro(f32::NAN, 1.0), 1.0);
        assert!(min_macro(1.0, f32::NAN).is_nan());
    }

    #[test]
    fn a_tiny_scale_counts_as_none() {
        assert!(!nonzero(0.0));
        assert!(!nonzero(0.00005));
        assert!(!nonzero(-0.0001));
        assert!(nonzero(0.00011));
        assert!(nonzero(-0.5));
    }

    #[test]
    fn eighty_percent_of_the_lods_rounds_half_to_even() {
        // (1 - 0.2) * n through lrintf: 0.8 * 5 = 4, 0.8 * 1 = 1 (then the count itself means the last LOD)
        assert_eq!(lrintf((1.0f32 - LOD_FRACTION) * 5.0), 4);
        assert_eq!(lrintf((1.0f32 - LOD_FRACTION) * 1.0), 1);
        assert_eq!(lrintf((1.0f32 - LOD_FRACTION) * 3.0), 2);
    }
}
