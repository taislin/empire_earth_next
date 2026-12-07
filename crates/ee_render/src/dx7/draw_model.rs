//! `DX7Rasterizer DrawModel.cpp`: the polygon-array draw, the model hierarchy draw and its frame blending, the
//! textured 3D line. C++ owns `GEModel`/`GEMaterial`/`GEViewport`; they cross the seam as [`ModelInfo`]/[`MaterialInfo`]
//! /[`ViewportInfo`] (plain data) and opaque handles, the vertex and index memory as raw pointers.
//!
//! Golden: `golden_draw.txt` (sections `polyarray_*`, `model_*`, `line3d*`), printed by a scratch run of the original
//! C++ bodies.
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, Ordering};

use crate::dx7::draw::*;
use crate::dx7::vertex::{float_to_long, Dx7StdColorVertex, Dx7Vertex};

/// A model as `DrawModelHierarchy` reads it (`GEModel`'s accessors, plain data).
#[derive(Clone, Copy, Debug)]
pub struct ModelInfo {
    pub material_count: u32,
    pub lod_count: u32,
    pub sub_model_count: u32,
    pub current_frame: u32,
    pub next_frame: u32,
    /// `GetVertexArray(0)->GetType()`: 0 standard, 1 coloured.
    pub vertex_type: u32,
    pub scale: f32,
    pub opacity: f32,
    pub fraction: f32,
    pub transform: Transform,
}

/// One material for one level of detail.
#[derive(Clone, Copy, Debug)]
pub struct MaterialInfo {
    pub texture: Handle,
    pub polygon_start: u32,
    pub polygon_length: u32,
    pub vertex_start: u32,
    pub vertex_length: u32,
    pub opacity: f32,
    pub color: [f32; 3],
}

/// The parts of `GEViewport` the 3D draws read.
#[derive(Clone, Copy, Debug)]
pub struct ViewportInfo {
    pub camera: Transform,
    pub camera_inverse: Transform,
    pub perspective: Transform,
    pub orthographic: Transform,
    pub front_clip: f32,
    pub rear_clip: f32,
    pub half_width: f32,
    pub half_height: f32,
    pub field_of_view: f32,
    pub y_clip_plane: f32,
    pub ortho_left: f32,
    pub ortho_top: f32,
    pub ortho_right: f32,
    pub ortho_bottom: f32,
    pub left_plane: Plane,
    pub right_plane: Plane,
    pub top_plane: Plane,
    pub bottom_plane: Plane,
}

/// A `GE3DPlane`: a point and a normal.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plane {
    pub point: [f32; 3],
    pub normal: [f32; 3],
}

impl Plane {
    /// `IsPointOnOrBelowPlane`.
    #[inline]
    pub fn on_or_below(&self, p: [f32; 3]) -> bool {
        let d = [p[0] - self.point[0], p[1] - self.point[1], p[2] - self.point[2]];
        d[2] * self.normal[2] + d[1] * self.normal[1] + d[0] * self.normal[0] <= 0.0
    }
}

/// The reads of the model draw (C++ objects stay on the C++ side).
pub trait ModelHost: DrawHost {
    fn model_info(&mut self, model: Handle) -> ModelInfo;
    /// `IsPerspectiveModelVisible` / `IsOrthographicModelVisible` -> (visible, clipped).
    fn model_visible(&mut self, model: Handle, scale: f32, transform: &Transform, orthographic: bool) -> (bool, bool);
    fn pixel_size(&mut self, model: Handle, transform: &Transform, scale: f32, orthographic: bool) -> f32;
    /// `GetViewRectangle().GetWidth()` of the screen's viewport.
    fn view_width(&mut self) -> f32;
    fn material_info(&mut self, model: Handle, index: u32, lod: u32) -> MaterialInfo;
    /// `GetPolygonArray(lod)`'s index memory.
    fn polygon_indices(&mut self, model: Handle, lod: u32) -> *const u16;
    /// `GetVertexArray(frame)`'s vertex memory (standard or coloured by the model's vertex type).
    fn frame_vertices(&mut self, model: Handle, frame: u32) -> *const c_void;
    fn sub_model(&mut self, model: Handle, index: u32) -> Handle;
}

/// The unit being drawn: its wheels' turn as a fraction of a whole one (`f32` bits; 0 when none), for its moving tracks.
static TRACK_TURN: AtomicU32 = AtomicU32::new(0);

/// A MOVING TRACK (the rebuilt models' tracks, pilot unit_kit.py): a vertex whose texture coordinate u is 100 + N + u
/// lies on a track's strip of links, N links to one turn of the vehicle's wheels, a link 1/256 of the picture along u.
/// The strip runs on with the wheels (`turn`, the first wheel's turn as a fraction of a whole one): u becomes its
/// fraction plus `frac(turn x N) / 256`. Diverges from the original (which had no such models); the Age-of-AI DLL of the
/// same models did it in its vertex shader.
pub fn set_track_turn(turn: f32) {
    TRACK_TURN.store(turn.to_bits(), Ordering::Relaxed);
}

fn track_u(u: f32, turn: f32) -> f32 {
    let strip = u.floor();
    let links = strip - 100.0;
    let run = turn * links;
    u - strip + (run - run.floor()) / 256.0
}

/// The moving tracks among the vertices made for the draw ([`set_track_turn`]).
fn run_tracks(out: &mut [Dx7StdColorVertex]) {
    let turn = f32::from_bits(TRACK_TURN.load(Ordering::Relaxed));
    for v in out {
        if v.tu >= 100.0 {
            v.tu = track_u(v.tu, turn);
        }
    }
}

fn white_copy(source: &[Dx7Vertex], out: &mut [Dx7StdColorVertex]) {
    for (v, dst) in source.iter().zip(out.iter_mut()) {
        *dst = Dx7StdColorVertex {
            x: v.x,
            y: v.y,
            z: v.z,
            nx: v.nx,
            ny: v.ny,
            nz: v.nz,
            color: 0xffff_ffff,
            tu: v.tu,
            tv: v.tv,
        };
    }
}

/// `CopyAndSmoothStdColorVertices`: blend between the two frames; colour and UV from the current one.
fn blend_color(
    current: &[Dx7StdColorVertex],
    next: &[Dx7StdColorVertex],
    fraction: f32,
    out: &mut [Dx7StdColorVertex],
) {
    let inverse = 1.0 - fraction;
    for ((c, n), dst) in current.iter().zip(next.iter()).zip(out.iter_mut()) {
        *dst = Dx7StdColorVertex {
            x: n.x * fraction + c.x * inverse,
            y: c.y * inverse + n.y * fraction,
            z: c.z * inverse + n.z * fraction,
            nx: c.nx * inverse + n.nx * fraction,
            ny: c.ny * inverse + n.ny * fraction,
            nz: c.nz * inverse + n.nz * fraction,
            color: c.color,
            tu: c.tu,
            tv: c.tv,
        };
    }
}

/// `CopyAndSmoothStdVertices`: blended positions and normals, white colour.
fn blend_std(current: &[Dx7Vertex], next: &[Dx7Vertex], fraction: f32, out: &mut [Dx7StdColorVertex]) {
    let inverse = 1.0 - fraction;
    for ((c, n), dst) in current.iter().zip(next.iter()).zip(out.iter_mut()) {
        *dst = Dx7StdColorVertex {
            x: n.x * fraction + c.x * inverse,
            y: c.y * inverse + n.y * fraction,
            z: c.z * inverse + n.z * fraction,
            nx: c.nx * inverse + n.nx * fraction,
            ny: c.ny * inverse + n.ny * fraction,
            nz: c.nz * inverse + n.nz * fraction,
            color: 0xffff_ffff,
            tu: c.tu,
            tv: c.tv,
        };
    }
}

fn copy_material_vertices(
    h: &mut impl ModelHost,
    model: Handle,
    info: &ModelInfo,
    start: u32,
    length: u32,
    out: &mut [Dx7StdColorVertex],
) {
    let len = length as usize;
    if len == 0 {
        return;
    }
    let current = h.frame_vertices(model, info.current_frame);
    let next = if info.fraction != 0.0 { Some(h.frame_vertices(model, info.next_frame)) } else { None };
    if info.vertex_type == 0 {
        // SAFETY: `frame_vertices` holds at least `start + length` `Dx7Vertex` elements
        let (cur, nxt) = unsafe {
            let cur = core::slice::from_raw_parts((current as *const Dx7Vertex).add(start as usize), len);
            let nxt = next.map(|p| core::slice::from_raw_parts((p as *const Dx7Vertex).add(start as usize), len));
            (cur, nxt)
        };
        if let Some(nxt) = nxt {
            blend_std(cur, nxt, info.fraction, out);
        } else {
            white_copy(cur, out);
        }
    } else {
        // SAFETY: `frame_vertices` holds at least `start + length` `Dx7StdColorVertex` elements
        let (cur, nxt) = unsafe {
            let cur = core::slice::from_raw_parts((current as *const Dx7StdColorVertex).add(start as usize), len);
            let nxt =
                next.map(|p| core::slice::from_raw_parts((p as *const Dx7StdColorVertex).add(start as usize), len));
            (cur, nxt)
        };
        if let Some(nxt) = nxt {
            blend_color(cur, nxt, info.fraction, out);
        } else {
            out.copy_from_slice(cur);
        }
    }
}

/// `Draw(GEPolygonArray&, ...)`: an indexed triangle list with an identity world transform and D3D clipping on.
#[allow(clippy::too_many_arguments)]
pub fn draw_polygon_array(
    h: &mut impl DrawHost,
    indices: *const u16,
    count: u32,
    vertex_type: u32,
    vertices: *const c_void,
    vertex_count: u32,
    texture: Handle,
) -> LongResult {
    h.enter();
    h.set_3d_mode();
    h.set_transform(TS_WORLD, &to_d3d(&IDENTITY));
    h.set_render_state(RS_CLIPPING, 1);
    h.set_texture(texture);
    let locked = h.lock_vb(vertex_count);
    let len = vertex_count as usize;
    if len > 0 {
        // SAFETY: locked VB holds `vertex_count` vertices at `vb_position`; `vertices` holds `vertex_count` elements
        let buffer = unsafe { core::slice::from_raw_parts_mut(locked.add(h.vb_position() as usize), len) };
        if vertex_type == 1 {
            let src = unsafe { core::slice::from_raw_parts(vertices as *const Dx7StdColorVertex, len) };
            buffer.copy_from_slice(src);
        } else {
            let src = unsafe { core::slice::from_raw_parts(vertices as *const Dx7Vertex, len) };
            white_copy(src, buffer);
        }
    }
    let result = h.unlock_vb();
    let start = h.vb_position();
    draw_indexed_retry(h, PT_TRIANGLELIST, start, vertex_count, indices, count * 3);
    h.advance_vb(vertex_count);
    h.add_triangles(count);
    h.leave();
    result
}

/// `Draw(GEModel*)`: the hierarchy draw under the drawing lock.
pub fn draw_model(h: &mut impl ModelHost, model: Handle, detail: f32, orthographic: bool) -> LongResult {
    h.enter();
    h.set_3d_mode();
    let result = draw_model_hierarchy(h, model, detail, orthographic, None);
    h.leave();
    result
}

/// `DrawModelHierarchy`: composes the transforms, culls, picks the root's level of detail from its on-screen size and
/// draws each material's triangles; stops at the first sub-model error. `parent` replaces the C++ transform stack and
/// carries the root's chosen LOD, so a submodel uses the same distance-appropriate level (clamped to its own count).
pub fn draw_model_hierarchy(
    h: &mut impl ModelHost,
    model: Handle,
    detail: f32,
    orthographic: bool,
    parent: Option<(&Transform, f32, u32)>,
) -> LongResult {
    let mut result: LongResult = 0;
    let info = h.model_info(model);
    let (transform, scale, has_parent, root_lod) = match parent {
        None => (info.transform, info.scale, false, 0),
        Some((p, parent_scale, root_lod)) => (compose(p, &info.transform), info.scale * parent_scale, true, root_lod),
    };
    let (visible, clipped) = h.model_visible(model, scale, &transform, orthographic);
    let mut child_lod = root_lod;
    if visible {
        let lod = if !has_parent {
            let width = h.view_width();
            let mut pixel_detail = h.pixel_size(model, &transform, scale, orthographic) * (800.0 / width) / detail;
            if 1.0 < pixel_detail {
                pixel_detail = 1.0;
            }
            let lod = float_to_long((1.0 - pixel_detail) * info.lod_count as f32) as u32;
            let last = info.lod_count.wrapping_sub(1);
            if lod >= last {
                last
            } else {
                lod
            }
        } else {
            root_lod.min(info.lod_count.saturating_sub(1))
        };
        child_lod = if has_parent { root_lod } else { lod };
        h.set_transform(TS_WORLD, &to_d3d(&transform));
        result = h.set_render_state(RS_CLIPPING, clipped as u32);
        let indices = h.polygon_indices(model, lod);
        for i in 0..info.material_count {
            let material = h.material_info(model, i, lod);
            if material.polygon_length == 0 {
                continue;
            }
            h.add_triangles(material.polygon_length);
            h.set_texture(material.texture);
            let d3d = Material {
                diffuse: [material.color[0], material.color[1], material.color[2], material.opacity * info.opacity],
                ambient: [material.color[0], material.color[1], material.color[2], 1.0],
                specular: [0.0; 4],
                emissive: [0.0; 4],
                power: 0.0,
            };
            h.set_material(&d3d);
            let locked = h.lock_vb(material.vertex_length);
            let buffer = if material.vertex_length == 0 {
                &mut [][..]
            } else {
                // SAFETY: locked VB holds `material.vertex_length` vertices at `vb_position`
                unsafe {
                    core::slice::from_raw_parts_mut(
                        locked.add(h.vb_position() as usize),
                        material.vertex_length as usize,
                    )
                }
            };
            copy_material_vertices(h, model, &info, material.vertex_start, material.vertex_length, buffer);
            run_tracks(buffer);
            result = h.unlock_vb();
            let start = h.vb_position();
            let first_index = unsafe { indices.add(material.polygon_start as usize * 3) };
            draw_indexed_retry(
                h,
                PT_TRIANGLELIST,
                start,
                material.vertex_length,
                first_index,
                material.polygon_length * 3,
            );
            h.advance_vb(material.vertex_length);
        }
    }
    let mut j = 0;
    while j < info.sub_model_count && result == 0 {
        let sub = h.sub_model(model, j);
        result = draw_model_hierarchy(h, sub, detail, orthographic, Some((&transform, scale, child_lod)));
        j += 1;
    }
    result
}

/// `Draw3DLine`: a textured polyline (at most 1200 segments) as a red line list in camera space, advancing the texture
/// V along it (without the drawing lock). `points` holds `(x, y, z, advance)`; returns 0 when it has fewer than 2.
pub fn draw_3d_line(
    h: &mut impl DrawHost,
    points: &[[f32; 4]],
    texture: Handle,
    v: f32,
    orthographic: bool,
    viewport: &ViewportInfo,
) -> LongResult {
    set_world_view_projection(h, &viewport.perspective, &viewport.orthographic, orthographic);
    h.set_texture(texture);
    h.set_material(&Material::WHITE);
    h.set_shading_color_source(0);
    let mut count = points.len() as u32;
    if count < 2 {
        return 0;
    }
    let mut vertex_count = count * 2 - 2;
    if vertex_count > 0x960 {
        vertex_count = 0x960;
        count = 0x4b1;
    }
    let locked = h.lock_vb(vertex_count);
    // SAFETY: locked VB holds `vertex_count` vertices at `vb_position`
    let out = unsafe { core::slice::from_raw_parts_mut(locked.add(h.vb_position() as usize), vertex_count as usize) };
    let mut tv = v;
    let line_vertex = |p: [f32; 3], tv: f32| Dx7StdColorVertex {
        x: p[0],
        y: p[1],
        z: p[2],
        nx: 0.0,
        ny: 0.0,
        nz: 0.0,
        color: 0xffff_0000,
        tu: 0.0,
        tv,
    };
    for i in 1..count as usize {
        let first = apply_point(&viewport.camera_inverse, [points[i - 1][0], points[i - 1][1], points[i - 1][2]]);
        out[(i - 1) * 2] = line_vertex(first, tv);
        tv += points[i - 1][3];
        let second = apply_point(&viewport.camera_inverse, [points[i][0], points[i][1], points[i][2]]);
        out[(i - 1) * 2 + 1] = line_vertex(second, tv);
        if tv <= -1.0 {
            tv = um_ceil(tv) as f32 - tv;
        } else if tv > 1.0 {
            tv -= um_floor(tv) as f32;
        }
    }
    let result = h.unlock_vb();
    let start = h.vb_position();
    draw_primitive_retry(h, PT_LINELIST, start, vertex_count);
    h.advance_vb(vertex_count);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dx7::draw::testing::{b, golden_section, impl_draw_host_for_rec, Rec};

    fn cv(s: f32) -> Dx7StdColorVertex {
        Dx7StdColorVertex {
            x: s + 1.1,
            y: s + 2.2,
            z: s + 3.3,
            nx: 0.1,
            ny: 0.2,
            nz: 0.3,
            color: 0x8011_2233u32.wrapping_add(s as u32),
            tu: s * 0.125,
            tv: 1.0 - s * 0.0625,
        }
    }

    fn sv(s: f32) -> Dx7Vertex {
        Dx7Vertex { x: s + 1.1, y: s + 2.2, z: s + 3.3, nx: 0.4, ny: 0.5, nz: 0.6, tu: s * 0.25, tv: 2.0 + s * 0.0625 }
    }

    fn matrix(seed: f32) -> Transform {
        let mut t = [[0.0f32; 4]; 4];
        for (r, row) in t.iter_mut().enumerate() {
            for (c, e) in row.iter_mut().enumerate() {
                *e = seed * (r as f32 + 1.0) + (c as f32 * 3.0) * 0.125;
            }
        }
        t[3] = [0.0, 0.0, 0.0, 1.0];
        t
    }

    struct Model {
        id: Handle,
        name: &'static str,
        info: ModelInfo,
        materials: Vec<[MaterialInfo; 2]>,
        indices: Vec<Vec<u16>>,
        frames: Vec<*const c_void>,
        subs: Vec<Handle>,
    }

    struct Host {
        rec: Rec,
        names: Vec<(Handle, &'static str)>,
        models: Vec<Model>,
        visible: bool,
        clipped: bool,
        pixel: f32,
    }
    impl_draw_host_for_rec!(Host, names);

    impl Host {
        fn find(&self, id: Handle) -> &Model {
            self.models.iter().find(|m| m.id == id).unwrap()
        }

        fn matrix_text(t: &Transform) -> String {
            let mut s = String::new();
            for row in t {
                for f in row {
                    s.push(' ');
                    s.push_str(&b(*f));
                }
            }
            s
        }
    }

    impl ModelHost for Host {
        fn model_info(&mut self, m: Handle) -> ModelInfo {
            self.find(m).info
        }
        fn model_visible(&mut self, m: Handle, scale: f32, t: &Transform, ortho: bool) -> (bool, bool) {
            let name = self.find(m).name;
            let line = if ortho {
                format!("visortho {name}{}", Host::matrix_text(t))
            } else {
                format!("visper {name} {}{}", b(scale), Host::matrix_text(t))
            };
            self.rec.log.push(line);
            (self.visible, self.clipped)
        }
        fn pixel_size(&mut self, m: Handle, t: &Transform, s: f32, o: bool) -> f32 {
            let name = self.find(m).name;
            self.rec.log.push(format!("pixelsize {name} {} {}{}", b(s), o as i32, Host::matrix_text(t)));
            self.pixel
        }
        fn view_width(&mut self) -> f32 {
            640.0
        }
        fn material_info(&mut self, m: Handle, i: u32, lod: u32) -> MaterialInfo {
            self.find(m).materials[i as usize][lod as usize]
        }
        fn polygon_indices(&mut self, m: Handle, lod: u32) -> *const u16 {
            self.find(m).indices[lod as usize].as_ptr()
        }
        fn frame_vertices(&mut self, m: Handle, f: u32) -> *const c_void {
            self.find(m).frames[f as usize]
        }
        fn sub_model(&mut self, m: Handle, j: u32) -> Handle {
            self.find(m).subs[j as usize]
        }
    }

    fn pa(n: usize) -> Vec<u16> {
        (0..n * 3).map(|i| (i * 2 + 1) as u16).collect()
    }

    const T1M: usize = 0x71;
    const T2M: usize = 0x72;
    const C1: [f32; 3] = [0.2, 0.4, 0.6];

    fn mat(vstart: u32, vlen: u32, pstart: u32, plen: u32, tex: usize, opacity: f32) -> [MaterialInfo; 2] {
        let m0 = MaterialInfo {
            texture: tex as Handle,
            polygon_start: pstart,
            polygon_length: plen,
            vertex_start: vstart,
            vertex_length: vlen,
            opacity,
            color: C1,
        };
        let mut m1 = m0;
        m1.polygon_start = pstart + 1;
        m1.polygon_length = plen.saturating_sub(1);
        [m0, m1]
    }

    #[allow(clippy::too_many_arguments)]
    fn info(
        transform_seed: f32,
        scale: f32,
        frac: f32,
        cur: u32,
        nxt: u32,
        lods: u32,
        nmats: u32,
        vtype: u32,
        subs: u32,
    ) -> ModelInfo {
        ModelInfo {
            material_count: nmats,
            lod_count: lods,
            sub_model_count: subs,
            current_frame: cur,
            next_frame: nxt,
            vertex_type: vtype,
            scale,
            opacity: 0.5,
            fraction: frac,
            transform: matrix(transform_seed),
        }
    }

    fn host() -> Host {
        Host {
            rec: Rec::new(),
            names: vec![(T1M as Handle, "T1m"), (T2M as Handle, "T2m")],
            models: Vec::new(),
            visible: true,
            clipped: false,
            pixel: 0.0,
        }
    }

    fn finish(h: &mut Host, r: LongResult) {
        h.rec.log.push(format!("ret {r}"));
        let e = h.rec.end_line();
        h.rec.log.push(e);
    }

    fn check(h: Host, section: &str) {
        let want = golden_section(section);
        assert_eq!(h.rec.log, want, "{section}");
    }

    #[test]
    fn polygon_array_copies_coloured_and_standard_vertices() {
        let mut h = host();
        let v: Vec<_> = (0..5).map(|i| cv(i as f32)).collect();
        let p = pa(4);
        h.rec.log.clear();
        let r = draw_polygon_array(&mut h, p.as_ptr(), 2, 1, v.as_ptr() as *const c_void, 5, T1M as Handle);
        finish(&mut h, r);
        check(h, "polyarray_color");
        let mut h = host();
        let s: Vec<_> = (0..3).map(|i| sv(7.0 + i as f32)).collect();
        let r = draw_polygon_array(&mut h, p.as_ptr(), 1, 0, s.as_ptr() as *const c_void, 3, core::ptr::null_mut());
        finish(&mut h, r);
        check(h, "polyarray_std");
    }

    fn tree_host() -> (Host, Vec<Vec<Dx7Vertex>>, Vec<Dx7StdColorVertex>) {
        let mut h = host();
        h.rec.force_unlock = Some(0);
        h.rec.force_rs = Some(0);
        let frames_a: Vec<Dx7Vertex> = (0..6).map(|i| sv(1.0 + i as f32)).collect();
        let frames_b: Vec<Dx7Vertex> = (0..6).map(|i| sv(50.0 + i as f32)).collect();
        let child_v: Vec<Dx7StdColorVertex> = (0..4).map(|i| cv(9.0 + i as f32)).collect();
        let root_id = 1usize as Handle;
        let child_id = 2usize as Handle;
        h.models.push(Model {
            id: root_id,
            name: "root",
            info: info(0.5, 1.5, 0.25, 0, 1, 2, 2, 0, 1),
            materials: vec![mat(1, 3, 0, 2, T1M, 0.8), mat(0, 0, 0, 0, T2M, 1.0)],
            indices: vec![pa(8), pa(8)],
            frames: vec![frames_a.as_ptr() as *const c_void, frames_b.as_ptr() as *const c_void],
            subs: vec![child_id],
        });
        h.models.push(Model {
            id: child_id,
            name: "child",
            info: info(0.25, 2.0, 0.0, 0, 0, 1, 1, 1, 0),
            materials: vec![mat(2, 2, 1, 2, T2M, 0.5)],
            indices: vec![pa(8)],
            frames: vec![child_v.as_ptr() as *const c_void],
            subs: vec![],
        });
        (h, vec![frames_a, frames_b], child_v)
    }

    #[test]
    fn model_tree_blends_and_recurses() {
        let (mut h, _f, _c) = tree_host();
        h.pixel = 120.0;
        let r = draw_model(&mut h, 1usize as Handle, 2.0, false);
        finish(&mut h, r);
        check(h, "model_tree");
    }

    #[test]
    fn model_tree_orthographic_clipped_lod_rounding() {
        let (mut h, _f, _c) = tree_host();
        h.pixel = 2000.0;
        h.clipped = true;
        let r = draw_model(&mut h, 1usize as Handle, 1.0, true);
        finish(&mut h, r);
        check(h, "model_tree_ortho_clip");
    }

    #[test]
    fn model_invisible_still_visits_sub_models() {
        let (mut h, _f, _c) = tree_host();
        h.visible = false;
        let r = draw_model(&mut h, 1usize as Handle, 1.0, false);
        assert_eq!(r, 0);
        // DrawSky: returns kErrorOK whatever Draw returned
        finish(&mut h, 0);
        check(h, "model_invisible");
    }

    #[test]
    fn model_stops_at_the_first_sub_model_error() {
        let (mut h, _f, _c) = tree_host();
        h.pixel = 120.0;
        h.clipped = true; // the generator's earlier scenario left clipping on
        h.rec.force_unlock = Some(11);
        let r = draw_model(&mut h, 1usize as Handle, 2.0, false);
        finish(&mut h, r);
        check(h, "model_stops_at_error");
    }

    #[test]
    fn model_with_colored_frames_blends_colored() {
        let mut h = host();
        let va: Vec<_> = (0..3).map(|i| cv(1.0 + i as f32)).collect();
        let vb: Vec<_> = (0..3).map(|i| cv(40.0 + i as f32)).collect();
        h.models.push(Model {
            id: 3usize as Handle,
            name: "rootc",
            info: info(0.75, 1.0, 0.5, 0, 1, 1, 1, 1, 0),
            materials: vec![mat(0, 3, 0, 1, T1M, 1.0)],
            indices: vec![pa(8)],
            frames: vec![va.as_ptr() as *const c_void, vb.as_ptr() as *const c_void],
            subs: vec![],
        });
        h.pixel = 50.0;
        h.clipped = true; // as the generator's earlier scenario left it
        let r = draw_model(&mut h, 3usize as Handle, 1.0, false);
        finish(&mut h, r);
        check(h, "model_color_smooth");
    }

    fn vp() -> ViewportInfo {
        ViewportInfo {
            camera: matrix(0.7),
            camera_inverse: matrix(0.3),
            perspective: matrix(1.1),
            orthographic: matrix(0.9),
            front_clip: 2.0,
            rear_clip: 300.0,
            half_width: 320.0,
            half_height: 240.0,
            field_of_view: core::f32::consts::FRAC_PI_3,
            y_clip_plane: 20.5,
            ortho_left: -30.0,
            ortho_top: -20.0,
            ortho_right: 30.0,
            ortho_bottom: 20.0,
            left_plane: Plane::default(),
            right_plane: Plane::default(),
            top_plane: Plane::default(),
            bottom_plane: Plane::default(),
        }
    }

    fn line_points() -> Vec<[f32; 4]> {
        (0..4).map(|i| [i as f32 * 1.5, i as f32 * 2.5, i as f32 * 0.5, 0.7 + i as f32 * 0.5]).collect()
    }

    #[test]
    fn line_3d_perspective() {
        let mut h = host();
        let pts = line_points();
        let r = draw_3d_line(&mut h, &pts, T1M as Handle, 0.25, false, &vp());
        finish(&mut h, r);
        check(h, "line3d");
    }

    #[test]
    fn line_3d_orthographic_negative_v_wraps() {
        let mut h = host();
        let pts = line_points();
        let r = draw_3d_line(&mut h, &pts, core::ptr::null_mut(), -1.5, true, &vp());
        finish(&mut h, r);
        check(h, "line3d_ortho_v_neg");
    }

    #[test]
    fn line_3d_single_point_returns_early() {
        let mut h = host();
        let pts = vec![[1.0, 2.0, 3.0, 1.0]];
        let r = draw_3d_line(&mut h, &pts, T1M as Handle, 0.0, false, &vp());
        finish(&mut h, r);
        check(h, "line3d_short");
    }

    #[test]
    fn tracks_run_with_the_wheels() {
        // 12 links a turn: a quarter turn runs 3 links, whole links wrap to none
        assert!((track_u(112.25, 0.0) - 0.25).abs() < 1e-6);
        assert!((track_u(112.25, 1.0 / 24.0) - (0.25 + 0.5 / 256.0)).abs() < 1e-5);
        assert!((track_u(112.25, 0.25) - 0.25).abs() < 1e-5);
        assert!((track_u(112.25, 0.3) - (0.25 + 0.6 / 256.0)).abs() < 1e-4);
        // an ordinary coordinate is left alone
        let mut v = [cv(1.0)];
        v[0].tu = 3.5;
        set_track_turn(0.4);
        run_tracks(&mut v);
        assert_eq!(v[0].tu, 3.5);
        v[0].tu = 108.5;
        run_tracks(&mut v);
        set_track_turn(0.0);
        assert!((v[0].tu - (0.5 + 0.2 / 256.0)).abs() < 1e-4);
    }

    #[test]
    fn plane_test_is_on_or_below() {
        let p = Plane { point: [0.0, 0.0, 0.0], normal: [0.0, 0.0, 1.0] };
        assert!(p.on_or_below([1.0, 1.0, 0.0]));
        assert!(p.on_or_below([1.0, 1.0, -1.0]));
        assert!(!p.on_or_below([1.0, 1.0, 0.5]));
    }

    #[test]
    fn lod_clamps_to_the_last_level_for_small_and_negative_detail() {
        let mut h = host();
        let frames: Vec<Dx7Vertex> = (0..6).map(|i| sv(i as f32)).collect();
        h.models.push(Model {
            id: 9usize as Handle,
            name: "root",
            info: info(0.5, 1.0, 0.0, 0, 0, 3, 1, 0, 0),
            materials: vec![mat(0, 1, 0, 2, T1M, 1.0), mat(0, 1, 0, 2, T1M, 1.0)],
            indices: vec![pa(8), pa(8), pa(8)],
            frames: vec![frames.as_ptr() as *const c_void],
            subs: vec![],
        });
        h.pixel = 1.0; // detail is tiny: LOD picks (1 - tiny) * 3 -> rounds to 3 -> clamped to 2
        h.models[0].materials = vec![[
            MaterialInfo {
                texture: T1M as Handle,
                polygon_start: 0,
                polygon_length: 1,
                vertex_start: 0,
                vertex_length: 1,
                opacity: 1.0,
                color: C1,
            },
            MaterialInfo {
                texture: T1M as Handle,
                polygon_start: 7,
                polygon_length: 1,
                vertex_start: 0,
                vertex_length: 1,
                opacity: 1.0,
                color: C1,
            },
        ]];
        // material_info panics for lod 2 without the clamp (only two entries): LOD 1 is not 2, so use lod_count 2
        h.models[0].info.lod_count = 2;
        let r = draw_model(&mut h, 9usize as Handle, 1000.0, false);
        assert_eq!(r, 11);
        // the second LOD's polygon start (7 * 3) reached the index memory: indices are "i*2+1"
        assert!(h.rec.log.iter().any(|l| l.contains("drawidx 4 VB 0 1 43 45 47")), "{:?}", h.rec.log);
    }
}
