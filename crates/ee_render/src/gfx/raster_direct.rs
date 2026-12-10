//! The raster table's model, material, vertex array and texture operations made on the Graphics Engine's Rust
//! objects directly (the graphics + LLE cluster's third round): the C++ table's lambdas (EERenderObject.cpp's
//! `gEERustRaster`) called the C++ shells' members, which forward to these same objects (`GEModel`, `GEMaterial`,
//! `GEVertexArray`, `GETexture`: cppobj.rs reads their Rust objects in place). Each function is the lambda's
//! statements over those forwarders, in their order. The rasterizer's state, the managers, the screen and the camera
//! stay the table's.
//!
//! A model built in Rust (`EeGfxModel::Built`, R4.5b step 3) is the renderer's: its operations are the table's
//! (`renderer::built_models`), reached through the renderer.

#![allow(clippy::unnecessary_cast)] // c_ulong and c_long are u64 and i64 on LP64

use std::ffi::c_void;
use std::sync::Mutex;

use ee_base::math::types::{Ge3DPoint, GeTransformation};

#[cfg(not(test))]
use crate::dx7::rastobj::{
    ee_dx7r_card_flag, ee_dx7r_set, ee_dx7r_set_blending, ee_dx7r_set_color, ee_dx7r_set_culling, ee_dx7r_set_float,
    ee_dx7r_set_fog_range, EeDx7RastColor, EeDx7RastSet, EeDx7Rasterizer,
};
use crate::ge::cppobj;
use crate::ge::modobj::{ee_ge_mod_dereference, ee_ge_mod_get, ee_ge_mod_ptr, EeGeModPtr, EeGeModVal, EeGeModel};
use crate::ge::rastobj::{
    ee_ge_rast_color, ee_ge_rast_get, ee_ge_rast_screen, ee_ge_rast_screen_set, EeGeRastColor, EeGeRastScreen,
    EeGeRastState, EeGeRastVal, EeGeRasterizer,
};
use crate::ge::smallobj::{ee_ge_mat_get, EeGeMat, EeGeMatField};
use crate::ge::vertarr::{ee_ge_va_get, ee_ge_va_set, ee_ge_va_size, EeGeVaField, EeGeVertexArray};
use crate::gfx::beam::{self, EeGfxBeamVertex};
use crate::gfx::effects::{EeGfxColor, EeGfxTexCoord};
use crate::gfx::mesh::{EeGfxMeshTriangle, EeGfxMeshVertex};
use crate::gfx::raster::{EeGfxFogAttributes, EeGfxGeModel, EeGfxModel, EeGfxObject, EeGfxTexture, ModelVolumes};
use crate::gfx::tags::{CppModels, EeGfxGraphicTags};
use crate::renderer::built_models::{BuiltModelId, BuiltModels, ModelCounts, TexAxis};
use crate::renderer::model_store::ModelDrawState;
use crate::renderer::models::AddressMode;
use crate::renderer::textures::{AnimatedTextures, MaterialTexture};

/// A GE model (`GEModel*`, the drawers' live model).
type GeModel = EeGfxGeModel;

fn model(m: GeModel) -> *mut EeGeModel {
    // SAFETY: a live GEModel (the drawers')
    unsafe { cppobj::counted::<EeGeModel>(m as usize) }
}

fn ptr(m: GeModel, field: EeGeModPtr) -> *mut c_void {
    // SAFETY: a live model
    unsafe { ee_ge_mod_ptr(model(m), field) }
}

fn val(m: GeModel, field: EeGeModVal) -> usize {
    // SAFETY: a live model
    unsafe { ee_ge_mod_get(model(m), field) as usize }
}

/// `GetMaterial(i)`'s Rust object.
fn material(m: GeModel, i: usize) -> *mut EeGeMat {
    // SAFETY: the model's materials (the C++ indexed them alike)
    unsafe { cppobj::counted::<EeGeMat>(*ptr(m, EeGeModPtr::Materials).cast::<usize>().add(i)) }
}

/// `GetSubModel(i)` of a GE model.
fn ge_sub_model(m: GeModel, i: u32) -> GeModel {
    // SAFETY: the model's sub-models
    unsafe { *ptr(m, EeGeModPtr::SubModels).cast::<GeModel>().add(i as usize) }
}

/// `GetVertexArray(0)`'s Rust object (the game's arrays are the base class: cppobj.rs `CppArray`).
fn vertices(m: GeModel) -> *mut EeGeVertexArray {
    // SAFETY: the model's vertex arrays; a live array
    unsafe { (*(*ptr(m, EeGeModPtr::VertexArrays).cast::<*const cppobj::CppArray>())).rust.cast::<EeGeVertexArray>() }
}

fn internal0(m: GeModel) -> GeTransformation {
    // SAFETY: the model's per-frame transformations
    unsafe { *ptr(m, EeGeModPtr::InternalTransforms).cast::<GeTransformation>() }
}

/// `f` on the renderer's built models.
#[cfg(not(test))]
fn with_built<R>(f: impl FnOnce(&mut BuiltModels) -> R) -> R {
    crate::gx::ffi::with_renderer(|r| f(r.built_models_mut()))
}

// the test builds have no GX: the built models are the test thread's
#[cfg(test)]
fn with_built<R>(f: impl FnOnce(&mut BuiltModels) -> R) -> R {
    thread_local! {
        static BUILT: std::cell::RefCell<BuiltModels> = std::cell::RefCell::default();
    }
    BUILT.with(|b| f(&mut b.borrow_mut()))
}

/// `f` on the renderer's animated textures (the textures' frames and stages: R4.5b step 5).
#[cfg(not(test))]
fn with_animated<R>(f: impl FnOnce(&mut AnimatedTextures) -> R) -> R {
    crate::gx::ffi::with_renderer(|r| f(r.animated_textures_mut()))
}

// the test builds have no GX: the animated textures are the test thread's
#[cfg(test)]
pub(crate) fn with_animated<R>(f: impl FnOnce(&mut AnimatedTextures) -> R) -> R {
    thread_local! {
        static ANIMATED: std::cell::RefCell<AnimatedTextures> = std::cell::RefCell::default();
    }
    ANIMATED.with(|a| f(&mut a.borrow_mut()))
}

/// `CreateModel(polygons, vertices, 1, 0, 1, sub_models, name, flags)` as a model built in Rust (flags 1: a vertex
/// array with colours).
pub(crate) fn create_model(counts: ModelCounts, name: &str, flags: u32) -> EeGfxModel {
    EeGfxModel::Built(with_built(|b| b.create(counts, name, flags == 1)))
}

/// `CreateSubModel(polygons, vertices, 1, 0, 1, 0, 0, 0, parent)` of a built model (none for any other).
pub(crate) fn create_sub_model(polygons: u32, vertices: u32, parent: EeGfxModel) -> EeGfxModel {
    match parent {
        EeGfxModel::Built(id) => {
            with_built(|b| b.create_sub(polygons, vertices, id)).map_or(EeGfxModel::NULL, EeGfxModel::Built)
        }
        EeGfxModel::Ge(_) => EeGfxModel::NULL,
    }
}

/// A built mesh's set values into a built model (`EEEffectMesh::Store`).
pub(crate) fn store_mesh(m: EeGfxModel, vertices: &[EeGfxMeshVertex], triangles: &[EeGfxMeshTriangle]) {
    if let EeGfxModel::Built(id) = m {
        with_built(|b| b.store_mesh(id, vertices, triangles));
    }
}

/// `f` on the draw state a setter on `m` writes (its root's, at `m`'s sub-model path: R4.5b step 1, the draws'
/// per-frame state as a `ModelDrawState` instead of the model's own fields); None for a stale built model.
fn edit_draw<R>(m: EeGfxModel, f: impl FnOnce(&mut ModelDrawState, &[u32]) -> R) -> Option<R> {
    match m {
        // SAFETY: a live model and its parents (the drawers')
        EeGfxModel::Ge(p) => Some(unsafe { EeGeModel::with_root_draw(model(p), f) }),
        EeGfxModel::Built(id) => with_built(|b| b.with_draw(id, f)),
    }
}

/// `m`'s own path from its root (`[]` for a root or a stale built model).
fn own_path(m: EeGfxModel) -> Vec<u32> {
    edit_draw(m, |_, path| path.to_vec()).unwrap_or_default()
}

// The mesh operations below (the vertices, the bounding volumes, the normals, material 0's ranges) are the procedural
// models' (R4.5b step 3): every one is built in Rust, so a GE model (a loaded one) has none of them done (0, nothing).

/// The vertex array's size (`GetSize()`).
pub(crate) fn vertex_count(m: EeGfxModel) -> u32 {
    match m {
        EeGfxModel::Built(id) => with_built(|b| b.vertex_count(id)),
        EeGfxModel::Ge(_) => 0,
    }
}

fn get<const N: usize>(a: *mut EeGeVertexArray, field: EeGeVaField, i: u32) -> [f32; N] {
    let mut out = [0.0; N];
    // SAFETY: a live array; room for the field's floats
    ee_ge_va_get(unsafe { &*a }, field, i, &mut out);
    out
}

fn set<const N: usize>(a: *mut EeGeVertexArray, field: EeGeVaField, i: u32, value: [f32; N]) {
    // SAFETY: a live array
    ee_ge_va_set(unsafe { &mut *a }, field, i, &value)
}

/// `GetVertexArray(0)->GetPoint(point, index)`.
pub(crate) fn vertex_point(m: EeGfxModel, index: u32) -> Ge3DPoint {
    match m {
        EeGfxModel::Built(id) => with_built(|b| b.vertex_point(id, index)),
        EeGfxModel::Ge(_) => Ge3DPoint::default(),
    }
}

/// `GetVertexArray(0)->SetPoint(point, index)`.
pub(crate) fn set_vertex_point(m: EeGfxModel, index: u32, point: &Ge3DPoint) {
    if let EeGfxModel::Built(id) = m {
        with_built(|b| b.set_vertex_point(id, index, point));
    }
}

pub(crate) fn opacity(m: EeGfxModel, opacity: f32) {
    edit_draw(m, |d, path| d.set_opacity(path, opacity));
}

pub(crate) fn transform(m: EeGfxModel, t: &GeTransformation) {
    edit_draw(m, |d, path| d.set_post(path, t.m));
}

pub(crate) fn pre_transform(m: EeGfxModel, t: &GeTransformation) {
    edit_draw(m, |d, path| d.set_pre(path, t.m));
}

/// The post-model transformation `t` scaled by (x, y, z) (`GETransformation::Scale`).
pub(crate) fn transform_scaled(m: EeGfxModel, t: &GeTransformation, x: f32, y: f32, z: f32) {
    let mut scaled = *t;
    scaled.scale(x, y, z);
    edit_draw(m, |d, path| d.set_post(path, scaled.m));
}

pub(crate) fn scale(m: EeGfxModel, scale: f32) {
    edit_draw(m, |d, path| d.set_scale(path, scale));
}

pub(crate) fn frame(m: EeGfxModel, frame: u32) {
    edit_draw(m, |d, path| d.set_frame(path, frame));
}

/// `SetGraphicsNextFrame(next)`, then `SetFractionalFramePosition(fraction)`.
pub(crate) fn tween(m: EeGfxModel, next: u32, fraction: f32) {
    edit_draw(m, |d, path| d.set_tween(path, next, fraction));
}

pub(crate) fn bounds(m: EeGfxModel) {
    if let EeGfxModel::Built(id) = m {
        with_built(|b| b.compute_bounds(id));
    }
}

pub(crate) fn normals(m: EeGfxModel) {
    if let EeGfxModel::Built(id) = m {
        with_built(|b| b.compute_normals(id));
    }
}

pub(crate) fn reference(m: EeGfxModel) {
    match m {
        EeGfxModel::Ge(p) => reference_counted(p),
        EeGfxModel::Built(id) => with_built(|b| b.reference(id)),
    }
}

/// `Reference` of a GE model's or a texture's reference counter (both `UReferenceCounter`s).
fn reference_counted(object: GeModel) {
    // SAFETY: a live reference-counted object (the drawers' model or texture)
    unsafe { cppobj::reference(object as usize) }
}

pub(crate) fn dereference(m: EeGfxModel) {
    match m {
        // SAFETY: a live model (`GEModel::Dereference`)
        EeGfxModel::Ge(p) => unsafe { ee_ge_mod_dereference(model(p)) },
        EeGfxModel::Built(id) => dereference_built(id),
    }
}

/// A built model's `Dereference` (it goes at its last: its draws' store entries with it).
pub(crate) fn dereference_built(id: BuiltModelId) {
    #[cfg(not(test))]
    crate::gx::ffi::with_renderer(|r| r.dereference_built(id));
    #[cfg(test)]
    with_built(|b| {
        b.dereference(id);
    });
}

/// `GetSubModel(i)`.
pub(crate) fn sub_model(m: EeGfxModel, i: u32) -> EeGfxModel {
    match m {
        EeGfxModel::Ge(p) => EeGfxModel::Ge(ge_sub_model(p, i)),
        EeGfxModel::Built(id) => with_built(|b| b.sub_model(id, i)).map_or(EeGfxModel::NULL, EeGfxModel::Built),
    }
}

/// `GetBoundingRadius(0)`.
pub(crate) fn bounding_radius(m: EeGfxModel) -> f32 {
    match m {
        // SAFETY: the model's per-frame radii
        EeGfxModel::Ge(p) => unsafe { *ptr(p, EeGeModPtr::BoundingRadii).cast::<f32>() },
        EeGfxModel::Built(id) => with_built(|b| b.bounding_radius(id)),
    }
}

/// A built model's centre, radius and box (None for a GE model or a stale one).
pub(crate) fn bounding_volumes(m: EeGfxModel) -> Option<ModelVolumes> {
    match m {
        EeGfxModel::Built(id) => with_built(|b| b.bounding_volumes(id)),
        EeGfxModel::Ge(_) => None,
    }
}

/// `GetMaterial(0)->SetTexture(texture, screen)` (in the draw state: R4.5b step 2).
pub(crate) fn material_texture(m: EeGfxModel, t: EeGfxTexture) {
    let texture = t.material();
    edit_draw(m, |d, path| d.set_material_texture(path, 0, texture));
}

/// `SetTexture(texture, screen)`: every material's, the sub-models' too (in the draw state).
pub(crate) fn own_texture(m: EeGfxModel, t: EeGfxTexture) {
    let texture = t.material();
    // the paths of `m` and of all its sub-models below it, each with its material count
    let paths = match m {
        EeGfxModel::Ge(p) => {
            let mut paths = Vec::new();
            let mut queue = vec![(p, own_path(m))];
            while let Some((p, path)) = queue.pop() {
                for j in 0..val(p, EeGeModVal::SubModelCount) as u32 {
                    let mut sub = path.clone();
                    sub.push(j);
                    queue.push((ge_sub_model(p, j), sub));
                }
                paths.push((path, val(p, EeGeModVal::MaterialCount)));
            }
            paths
        }
        EeGfxModel::Built(id) => with_built(|b| b.material_paths(id)),
    };
    edit_draw(m, |d, _| {
        for (path, count) in &paths {
            for i in 0..*count {
                d.set_material_texture(path, i, texture);
            }
        }
    });
}

/// `GetMaterial(0)->SetColor(color)` (in the draw state: R4.5b step 2).
pub(crate) fn color(m: EeGfxModel, c: EeGfxColor) {
    edit_draw(m, |d, path| d.set_material_color(path, 0, [c.red, c.green, c.blue]));
}

/// `GetMaterial(0)->SetOpacity(opacity)` (in the draw state).
pub(crate) fn material_opacity(m: EeGfxModel, opacity: f32) {
    edit_draw(m, |d, path| d.set_material_opacity(path, 0, opacity));
}

/// Material 0's ranges: polygons from 0 (LOD 0), vertices from 0.
pub(crate) fn material_ranges(m: EeGfxModel, polygons: u32, vertices: u32) {
    if let EeGfxModel::Built(id) = m {
        with_built(|b| b.material_ranges(id, polygons, vertices));
    }
}

/// Vertex array 0's points (and normals) copied from `from` to `to`, as many as both have (the farm's ground and
/// crops into their draw copies).
pub(crate) fn copy_vertices(from: EeGfxModel, to: EeGfxModel, with_normals: bool) {
    if let (EeGfxModel::Built(from), EeGfxModel::Built(to)) = (from, to) {
        with_built(|b| b.copy_vertices(from, to, with_normals));
    }
}

/// What the texture-coordinate scrolls changed (`model_scroll_v` / `_u`), put back by the restores (the graphics
/// thread's, as the C++'s statics).
static KEPT_V: Mutex<Vec<f32>> = Mutex::new(Vec::new());
static KEPT_U: Mutex<Vec<f32>> = Mutex::new(Vec::new());

/// Each vertex's coordinate `axis` moved by `delta`, the old values kept.
fn scroll(m: EeGfxModel, axis: TexAxis, delta: f32, kept: Option<&Mutex<Vec<f32>>>) {
    match m {
        EeGfxModel::Ge(p) => scroll_array(vertices(p), axis, delta, kept),
        EeGfxModel::Built(id) => {
            let old = with_built(|b| b.scroll(id, axis, delta));
            if let Some(k) = kept {
                *k.lock().unwrap() = old;
            }
        }
    }
}

fn scroll_array(a: *mut EeGeVertexArray, axis: TexAxis, delta: f32, kept: Option<&Mutex<Vec<f32>>>) {
    let which = axis.index();
    let mut kept = kept.map(|k| k.lock().unwrap());
    if let Some(k) = kept.as_mut() {
        k.clear();
    }
    // SAFETY: a live array
    let n = ee_ge_va_size(unsafe { &*a }, false);
    for i in 0..n {
        let mut uv: [f32; 2] = get(a, EeGeVaField::Uv, i);
        if let Some(k) = kept.as_mut() {
            k.push(uv[which]);
        }
        uv[which] += delta;
        set(a, EeGeVaField::Uv, i, uv);
    }
}

fn restore(m: EeGfxModel, axis: TexAxis, kept: &Mutex<Vec<f32>>) {
    match m {
        EeGfxModel::Ge(p) => restore_array(vertices(p), axis, kept),
        EeGfxModel::Built(id) => {
            let kept = kept.lock().unwrap();
            with_built(|b| b.restore(id, axis, &kept));
        }
    }
}

fn restore_array(a: *mut EeGeVertexArray, axis: TexAxis, kept: &Mutex<Vec<f32>>) {
    let which = axis.index();
    let kept = kept.lock().unwrap();
    // SAFETY: a live array
    let n = ee_ge_va_size(unsafe { &*a }, false);
    for i in 0..n {
        let mut uv: [f32; 2] = get(a, EeGeVaField::Uv, i);
        uv[which] = kept[i as usize];
        set(a, EeGeVaField::Uv, i, uv);
    }
}

pub(crate) fn scroll_v(m: EeGfxModel, delta: f32) {
    scroll(m, TexAxis::V, delta, Some(&KEPT_V));
}

pub(crate) fn restore_v(m: EeGfxModel) {
    restore(m, TexAxis::V, &KEPT_V);
}

pub(crate) fn scroll_u(m: EeGfxModel, delta: f32) {
    scroll(m, TexAxis::U, delta, Some(&KEPT_U));
}

pub(crate) fn restore_u(m: EeGfxModel) {
    restore(m, TexAxis::U, &KEPT_U);
}

/// The v coordinates moved by `delta`, nothing kept.
pub(crate) fn shift_v(m: EeGfxModel, delta: f32) {
    scroll(m, TexAxis::V, delta, None);
}

/// The tracer beam's vertices before the stretch.
static KEPT_BEAM: Mutex<Vec<EeGfxBeamVertex>> = Mutex::new(Vec::new());

fn set_beam_vertices(a: *mut EeGeVertexArray, values: &[EeGfxBeamVertex]) {
    for (i, v) in values.iter().enumerate() {
        set(a, EeGeVaField::Point, i as u32, [v.point.x, v.point.y, v.point.z]);
        set(a, EeGeVaField::Uv, i as u32, [v.coord.u, v.coord.v]);
    }
}

/// The draw-state paths of a GE model's sub-models (its own path, then each sub-model's index).
fn sub_paths(m: GeModel) -> Vec<Vec<u32>> {
    let own = own_path(EeGfxModel::Ge(m));
    (0..val(m, EeGeModVal::SubModelCount) as u32)
        .map(|j| {
            let mut path = own.clone();
            path.push(j);
            path
        })
        .collect()
}

/// EEE3DTracerBeam::DrawPass6's stretch (0xfca9b): vertex array 0 kept and stretched (beam.rs), the sub-models'
/// frame-0 internal ys stretched in the draw state (the model's own transforms untouched), the bounding volumes. The
/// beam is a loaded (GE) model: nothing for a built one.
pub(crate) fn stretch(m: EeGfxModel, length: f32, width: f32, scroll: f32) {
    let EeGfxModel::Ge(p) = m else { return };
    let a = vertices(p);
    let mut kept = KEPT_BEAM.lock().unwrap();
    // SAFETY: a live array
    let n = ee_ge_va_size(unsafe { &*a }, false);
    *kept = (0..n)
        .map(|i| {
            let [x, y, z] = get(a, EeGeVaField::Point, i);
            let [u, v] = get(a, EeGeVaField::Uv, i);
            EeGfxBeamVertex { point: Ge3DPoint { x, y, z }, coord: EeGfxTexCoord { u, v } }
        })
        .collect();
    let mut stretched = kept.clone();
    beam::stretch(&mut stretched, length, width, scroll);
    set_beam_vertices(a, &stretched);
    drop(kept);
    for (j, path) in sub_paths(p).into_iter().enumerate() {
        let mut t = internal0(ge_sub_model(p, j as u32));
        t.m[1][3] = beam::stretch_y(t.y(), length);
        edit_draw(m, |d, _| d.set_internal_frame0(&path, Some(t.m)));
    }
    bounds(m);
}

/// The stretch put back: the vertices, the sub-models' internal transforms.
pub(crate) fn unstretch(m: EeGfxModel) {
    let EeGfxModel::Ge(p) = m else { return };
    let kept = KEPT_BEAM.lock().unwrap();
    set_beam_vertices(vertices(p), &kept);
    drop(kept);
    for path in sub_paths(p) {
        edit_draw(m, |d, _| d.set_internal_frame0(&path, None));
    }
}

/// A gate side's sub-model 0 placed against its internal offset (EEROUnits::DrawUnitModel): its post-model
/// transformation's position minus the internal one's times `scale`; the transformation set (in the draw state). A
/// unit's loaded (GE) model: the identity for a built one.
pub(crate) fn sub_model_offset(m: EeGfxModel, scale: f32) -> GeTransformation {
    let EeGfxModel::Ge(p) = m else { return GeTransformation::IDENTITY };
    let sub = ge_sub_model(p, 0);
    let path = sub_paths(p).swap_remove(0);
    // (a model's post-model transformation is the identity until a draw sets one)
    let mut t =
        edit_draw(m, |d, _| d.post(&path)).flatten().map_or(GeTransformation::IDENTITY, |m| GeTransformation { m });
    let i = internal0(sub);
    // (the C++'s `* -1.0f`: a negation, bit for bit)
    t.m[0][3] = -(i.x() * scale);
    t.m[1][3] = -(i.y() * scale);
    t.m[2][3] = -(i.z() * scale);
    edit_draw(m, |d, _| d.set_post(&path, t.m));
    t
}

/// `GetFrameCount` of a texture: its animated texture's frames; a fixed frame of one has none of its own (the
/// original's frame textures had no frame array).
fn frame_count(t: EeGfxTexture) -> u32 {
    match t.material() {
        Some(m) if m.frame.is_none() => with_animated(|a| a.frame_count(m.texture)),
        _ => 0,
    }
}

/// `GetFrameTexture(frame)` (format 0) of a texture with `frame` in its frames: frame 0 is the texture itself, any
/// other that fixed frame of it.
fn frame_texture(t: EeGfxTexture, frame: u32) -> Option<MaterialTexture> {
    let m = t.material()?;
    Some(if frame == 0 { m } else { MaterialTexture { texture: m.texture, frame: Some(frame) } })
}

fn texture_index(mat: *mut EeGeMat) -> u32 {
    // SAFETY: a live material
    unsafe { ee_ge_mat_get(mat, EeGeMatField::TextureIndex, 0) }
}

/// A unit model's frame textures (EEROUnits::DrawUnitModel 0x515cc7: past the frame count, frame 0): for each
/// material after the first, its frame of `texture`, then every sub-model's materials' frames (those in range), in
/// the draw state. (The original set the sub-models' frames again for each material after the first: the same
/// frames each time.) A unit's loaded (GE) model: nothing for a built one (one material).
pub(crate) fn frame_textures(m: EeGfxModel, t: EeGfxTexture) {
    let EeGfxModel::Ge(p) = m else { return };
    let count = val(p, EeGeModVal::MaterialCount);
    if t.is_none() || count <= 1 {
        return;
    }
    let own = own_path(m);
    let frames = frame_count(t);
    let mut sets = Vec::new();
    for i in 1..count {
        let index = texture_index(material(p, i));
        // (past the frames, frame 0: none for a fixed frame's texture, which has no frames)
        let frame = if index < frames { frame_texture(t, index) } else { frame_texture(t, 0).filter(|_| frames > 0) };
        sets.push((own.clone(), i, frame));
    }
    for s in 0..val(p, EeGeModVal::SubModelCount) as u32 {
        let sub = ge_sub_model(p, s);
        let mut path = own.clone();
        path.push(s);
        for j in 0..val(sub, EeGeModVal::MaterialCount) {
            let index = texture_index(material(sub, j));
            if index < frames {
                sets.push((path.clone(), j, frame_texture(t, index)));
            }
        }
    }
    edit_draw(m, |d, _| {
        for (path, i, texture) in &sets {
            d.set_material_texture(path, *i, *texture);
        }
    });
}

/// `SetFrame(frame)`: the frame the renderer's texture shows from now (a fixed frame's texture follows no frame).
pub(crate) fn texture_frame(t: EeGfxTexture, frame: u32) {
    if let Some(m) = t.material().filter(|m| m.frame.is_none()) {
        with_animated(|a| a.set_frame(m.texture, frame));
    }
}

/// `SetStageTextureAddressingMode(kAddressingWrap)`: the renderer's texture sampled wrapped from now.
pub(crate) fn texture_wrap(t: EeGfxTexture) {
    if let Some(m) = t.material() {
        with_animated(|a| a.set_address_mode(m.texture, AddressMode::Wrap));
    }
}

/// `SetGroupColor(color, part)` of a graphic object (`EEGraphicObject*`): its tag store's colour groups (tags.rs).
pub(crate) fn group_color(object: EeGfxObject, c: EeGfxColor, part: u32) {
    if object.is_null() {
        return;
    }
    // SAFETY: a live graphic object's `mTags` (the registered layout's)
    unsafe {
        let tags = std::ptr::read_unaligned(std::ptr::with_exposed_provenance::<*const EeGfxGraphicTags>(
            object as usize + crate::gfx::effect_reads::layout().gobj_tags as usize,
        ));
        if let Some(tags) = tags.as_ref() {
            tags.set_color(&CppModels, part as usize, [c.red, c.green, c.blue]);
        }
    }
}

// ---- the rasterizer's state (the DX7 rasterizer's overrides and the base's inline getters: the game's only
// rasterizer is the DX7 one, its two Rust objects given by the table's `rasterizer`)

/// The current rasterizer's Rust objects and the screen.
#[derive(Clone, Copy)]
pub(crate) struct Rast {
    pub(crate) dx7: *mut EeDx7Rasterizer,
    pub(crate) ge: *mut EeGeRasterizer,
    pub(crate) screen: u32,
}

impl Rast {
    fn screen_state(self) -> &'static EeGeRastScreen {
        // SAFETY: the live rasterizer's screen record (read before the next state call)
        unsafe { &*ee_ge_rast_screen(self.ge, self.screen) }
    }
    fn set(self, which: EeDx7RastSet, value: u32) {
        // SAFETY: the live rasterizer
        unsafe { ee_dx7r_set(self.dx7, which, value as u32, self.screen) }
    }
    pub(crate) fn set_fog(self, state: u32) {
        self.set(EeDx7RastSet::Fog, state)
    }
    pub(crate) fn set_zbuffer(self, mode: u32) {
        self.set(EeDx7RastSet::ZBuffer, mode)
    }
    pub(crate) fn set_zcompare(self, mode: u32) {
        self.set(EeDx7RastSet::ZCompare, mode)
    }
    pub(crate) fn set_shading_source(self, source: u32) {
        self.set(EeDx7RastSet::ShadingColorSource, source)
    }
    pub(crate) fn set_alpha_testing(self, state: u32) {
        self.set(EeDx7RastSet::AlphaTesting, state)
    }
    pub(crate) fn set_ambient(self, c: EeGfxColor) {
        self.set_color(EeDx7RastColor::Ambient, c)
    }
    pub(crate) fn set_fog_color(self, c: EeGfxColor) {
        self.set_color(EeDx7RastColor::Fog, c)
    }
    pub(crate) fn set_alpha_ref(self, value: f32) {
        // SAFETY: as above
        unsafe { ee_dx7r_set_float(self.dx7, false, value, self.screen) }
    }
    pub(crate) fn set_ambient_intensity(self, value: f32) {
        // SAFETY: as above
        unsafe { ee_dx7r_set_float(self.dx7, true, value, self.screen) }
    }
    fn set_color(self, which: EeDx7RastColor, c: EeGfxColor) {
        let color = EeGeRastColor { red: c.red, green: c.green, blue: c.blue };
        // SAFETY: as above
        unsafe { ee_dx7r_set_color(self.dx7, which, &color, self.screen) }
    }
    pub(crate) fn set_blending(self, source: u32, destination: u32) {
        // SAFETY: as above
        unsafe { ee_dx7r_set_blending(self.dx7, source as u32, destination as u32, self.screen) }
    }
    pub(crate) fn set_culling(self, mode: u32) {
        // SAFETY: as above
        unsafe { ee_dx7r_set_culling(self.dx7, mode as u32) }
    }
    pub(crate) fn set_fog_range(self, start: f32, end: f32) {
        // SAFETY: as above
        unsafe { ee_dx7r_set_fog_range(self.dx7, start, end, self.screen) }
    }
    /// `SetFogType`: the base's (the DX7 rasterizer does not override it).
    pub(crate) fn set_fog_type(self, kind: u32) {
        // SAFETY: as above
        unsafe { ee_ge_rast_screen_set(self.ge, self.screen, EeGeRastState::FogType, kind as isize) }
    }
    pub(crate) fn can_modulate_alpha(self) -> bool {
        // SAFETY: as above
        unsafe { ee_dx7r_card_flag(self.dx7, self.screen, false) }
    }
    pub(crate) fn ambient(self) -> EeGfxColor {
        // SAFETY: the rasterizer's ambient colour
        let c = unsafe { *ee_ge_rast_color(self.ge, false) };
        EeGfxColor { red: c.red, green: c.green, blue: c.blue }
    }
    pub(crate) fn culling(self) -> u32 {
        // SAFETY: the live rasterizer
        unsafe { ee_ge_rast_get(self.ge, EeGeRastVal::Culling) as u32 }
    }
    pub(crate) fn fog(self) -> u32 {
        self.screen_state().fog_state as u32
    }
    pub(crate) fn zbuffer(self) -> u32 {
        self.screen_state().z_buffer as u32
    }
    pub(crate) fn zcompare(self) -> u32 {
        self.screen_state().z_compare as u32
    }
    pub(crate) fn alpha_testing(self) -> u32 {
        self.screen_state().alpha_testing as u32
    }
    pub(crate) fn alpha_ref(self) -> f32 {
        self.screen_state().alpha_testing_ref_value
    }
    pub(crate) fn blending(self) -> (u32, u32) {
        let s = self.screen_state();
        (s.blend_source as u32, s.blend_destination as u32)
    }
    pub(crate) fn fog_attributes(self) -> EeGfxFogAttributes {
        let f = self.screen_state().fog;
        EeGfxFogAttributes {
            kind: f.kind as u32,
            color: EeGfxColor { red: f.color.red, green: f.color.green, blue: f.color.blue },
            start: f.start,
            end: f.end,
            scale: f.scale,
        }
    }
}

// the test builds have no DX7 rasterizer (rastobj.rs imports the C++): its calls are never made there
#[cfg(test)]
use no_dx7::*;
#[cfg(test)]
mod no_dx7 {
    use super::*;
    pub(crate) struct EeDx7Rasterizer;
    #[derive(Clone, Copy)]
    pub(crate) enum EeDx7RastSet {
        AlphaTesting,
        Fog,
        ShadingColorSource,
        ZBuffer,
        ZCompare,
    }
    #[derive(Clone, Copy)]
    pub(crate) enum EeDx7RastColor {
        Ambient,
        Fog,
    }
    pub(crate) unsafe fn ee_dx7r_set(_: *mut EeDx7Rasterizer, _: EeDx7RastSet, _: u32, _: u32) {
        unreachable!()
    }
    pub(crate) unsafe fn ee_dx7r_set_float(_: *mut EeDx7Rasterizer, _: bool, _: f32, _: u32) {
        unreachable!()
    }
    pub(crate) unsafe fn ee_dx7r_set_color(
        _: *mut EeDx7Rasterizer,
        _: EeDx7RastColor,
        _: *const EeGeRastColor,
        _: u32,
    ) {
        unreachable!()
    }
    pub(crate) unsafe fn ee_dx7r_set_blending(_: *mut EeDx7Rasterizer, _: u32, _: u32, _: u32) {
        unreachable!()
    }
    pub(crate) unsafe fn ee_dx7r_set_culling(_: *mut EeDx7Rasterizer, _: u32) {
        unreachable!()
    }
    pub(crate) unsafe fn ee_dx7r_set_fog_range(_: *mut EeDx7Rasterizer, _: f32, _: f32, _: u32) {
        unreachable!()
    }
    pub(crate) unsafe fn ee_dx7r_card_flag(_: *mut EeDx7Rasterizer, _: u32, _: bool) -> bool {
        unreachable!()
    }
}

#[cfg(test)]
#[path = "raster_direct_tests.rs"]
mod tests;
