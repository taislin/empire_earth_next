//! Models built in Rust (R4.5b step 3, docs/progress/renderer-simplification-plan.md): the procedural models the
//! draws make (the effects' planes, the selection and area-effect rings, the ground shadows' quad, the farm's, the
//! volcano's and the earthquake's meshes, rain and snow, the sky's) as renderer-owned meshes in a table of typed
//! generational ids, apart from the Graphics Engine's model manager (which now only loads models).
//!
//! A built model keeps what `GEModelManager::CreateModel` made of its counts (one frame, one material, one level of
//! detail, `polygons` triangles over `vertices` vertices, a vertex array with colours or without), the operations the
//! draws make on it (the mesh stored, a vertex moved, the vertices copied, the normals and the bounding volumes
//! computed, material 0's ranges), its sub-models and its draw state ([`ModelDrawState`], the root's, as the GE
//! models' since R4.5b step 1). Its draw is its [`LoadedModel`] in the [`super::model_store::ModelStore`] (a dynamic
//! entry, rebuilt when the model changed since), walked as every other model is.
//!
//! The geometry is `GEModel`'s (`crate::ge::model_geom`), in the same `f32` order: the farm's and the volcano's
//! bounding radii reach the effects' saved state (EFST), so they must be the GE model's to the bit.

use ee_base::math::types::{Ge3DPoint, GeBoundingBox};
use ee_sim::geom::collision::{CollisionFrame, CollisionMaterial, CollisionModel, CollisionModelId, CollisionStore};
use ee_sim::world::unit::ModelVolumes;

use crate::ge::model_geom;
use crate::geval::vertarr::{float_to_long, rgb_make};
use crate::gfx::mesh::{
    EeGfxMeshTriangle, EeGfxMeshVertex, EE_GFX_MESH_COLOR, EE_GFX_MESH_COORD, EE_GFX_MESH_NORMAL, EE_GFX_MESH_OPACITY,
    EE_GFX_MESH_POINT,
};

use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds, IDENTITY_TRANSFORM};
use super::ids::{Id, Table};
use super::model_store::{ModelDrawState, ModelId};
use super::models::{MeshData, MeshHasher, MeshKey, MeshTable, ModelVertex};

/// The typed id of a [`BuiltModel`] in [`BuiltModels`].
pub type BuiltModelId = Id<BuiltModel>;

/// What a model is made with: its triangles, its vertices and its sub-model slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModelCounts {
    pub polygons: u32,
    pub vertices: u32,
    pub sub_models: u32,
}

/// A texture coordinate the scrolls move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexAxis {
    U,
    V,
}

impl TexAxis {
    /// The coordinate's place in a vertex's (u, v).
    pub fn index(self) -> usize {
        match self {
            TexAxis::U => 0,
            TexAxis::V => 1,
        }
    }
}

/// One vertex of a built model: what `GEVertexArray` keeps of it (a vertex array without colours reads white).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct BuiltVertex {
    point: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    /// the packed ARGB colour (`GXVERTEX_STD_COLOR`'s; 0 as made, as the GE array's)
    color: u32,
}

/// Material 0's ranges (`GEMaterial`'s, LOD 0): white, opaque, untextured unless a draw sets otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct BuiltMaterial {
    polygon_start: u32,
    polygon_length: u32,
    vertex_start: u32,
    vertex_length: u32,
}

/// Each farm mesh owns one registration, including the independently replaced crop child.
#[derive(Debug)]
struct FarmCollision {
    store: CollisionStore,
    id: CollisionModelId,
    revision: u64,
}

impl Drop for FarmCollision {
    fn drop(&mut self) {
        self.store.remove(self.id);
    }
}

/// A model built in Rust (see the module's documentation).
#[derive(Debug)]
pub struct BuiltModel {
    /// the name it was made with (its meshes' key; a sub-model has its parent's)
    name: Vec<u8>,
    /// a vertex array with colours and opacities (`CreateModel`'s flags 1), else without (reads white, opaque)
    colored: bool,
    vertices: Vec<BuiltVertex>,
    /// three per triangle
    indices: Vec<u16>,
    material: BuiltMaterial,
    /// the bounding volumes as `ComputeBoundingVolumes` left them (the unit box, the origin and 0 before)
    center: Ge3DPoint,
    radius: f32,
    bounds: GeBoundingBox,
    /// the sub-model slots (`CreateModel`'s count) and the parent of a sub-model
    subs: Vec<Option<BuiltModelId>>,
    parent: Option<BuiltModelId>,
    /// the references from outside (a root's: it goes at the dereference of its last one, or of none)
    references: u32,
    /// the draws' state of the model as a root (a sub-model's setters write its root's, at its path)
    draw: ModelDrawState,
    /// bumped by every change of the mesh, the bounding volumes, the ranges or the sub-models (a root's covers its
    /// sub-models'): the draw rebuilds its [`LoadedModel`] when it moved since the last
    revision: u64,
    /// a root's entry in the model store and the revision it was built at
    synced: Option<(ModelId, u64)>,
    collision: Option<FarmCollision>,
    /// what the last kept scroll of each texture axis changed (u, v), put back by its restore
    kept: [Vec<f32>; 2],
}

impl BuiltModel {
    fn new(name: Vec<u8>, counts: ModelCounts, colored: bool) -> BuiltModel {
        let ModelCounts { polygons, vertices, sub_models } = counts;
        BuiltModel {
            name,
            colored,
            vertices: vec![BuiltVertex::default(); vertices as usize],
            indices: vec![0; polygons as usize * 3],
            material: BuiltMaterial::default(),
            center: Ge3DPoint::default(),
            radius: 0.0,
            bounds: GeBoundingBox::new(Ge3DPoint::default(), Ge3DPoint::new(1.0, 1.0, 1.0)),
            subs: vec![None; sub_models as usize],
            parent: None,
            references: 0,
            draw: ModelDrawState::default(),
            revision: 0,
            synced: None,
            collision: None,
            kept: [Vec::new(), Vec::new()],
        }
    }

    fn points(&self) -> Vec<Ge3DPoint> {
        self.vertices.iter().map(|v| Ge3DPoint { x: v.point[0], y: v.point[1], z: v.point[2] }).collect()
    }

    /// What a draw uploads: the vertices (white without colours), the triangles.
    fn mesh_data(&self) -> MeshData {
        let white = !self.colored;
        let vertices = self
            .vertices
            .iter()
            .map(|v| ModelVertex {
                position: v.point,
                normal: v.normal,
                color: if white { 0xffff_ffff } else { v.color },
                uv: v.uv,
            })
            .collect();
        MeshData {
            vertex_count: self.vertices.len() as u32,
            frame_count: 1,
            vertices,
            indices: self.indices.clone(),
            lods: std::iter::once(0..self.indices.len() as u32).collect(),
        }
    }

    /// The mesh's key: the name, the path, the counts and a hash of the vertices and triangles.
    fn mesh_key(&self, path: &[u32], data: &MeshData) -> MeshKey {
        let mut hasher = MeshHasher::default();
        for v in &data.vertices {
            for &f in v.position.iter().chain(&v.normal).chain(&v.uv) {
                hasher.write_f32(f);
            }
            hasher.write_u32(v.color);
        }
        for &i in &data.indices {
            hasher.write_u16(i);
        }
        MeshKey {
            name: self.name.clone(),
            path: path.to_vec(),
            vertices: data.vertex_count,
            frames: 1,
            polygons: (self.indices.len() / 3) as u32,
            content_hash: hasher.finish(),
        }
    }
}

/// The renderer's table of built models.
#[derive(Default)]
pub struct BuiltModels {
    models: Table<BuiltModel>,
}

impl BuiltModels {
    /// `CreateModel(polygons, vertices, 1 material, 0 tag points, 1 frame, sub_models, name, flags)`: a vertex array
    /// with colours for `colored` (flags 1). No reference is taken.
    pub fn create(&mut self, counts: ModelCounts, name: &str, colored: bool) -> BuiltModelId {
        self.models.insert(BuiltModel::new(name.as_bytes().to_vec(), counts, colored))
    }

    /// `CreateSubModel(polygons, vertices, 1, 0, 1, 0 sub-models, flags 0, index 0, parent)`: the parent's sub-model 0
    /// (the one there before goes, with its own), named as its parent, its vertices without colours. None for a
    /// stale parent or one without sub-model slots.
    pub fn create_sub(&mut self, polygons: u32, vertices: u32, parent: BuiltModelId) -> Option<BuiltModelId> {
        let p = self.models.get(parent)?;
        if p.subs.is_empty() {
            return None;
        }
        let mut sub = BuiltModel::new(p.name.clone(), ModelCounts { polygons, vertices, sub_models: 0 }, false);
        sub.parent = Some(parent);
        let id = self.models.insert(sub);
        let old = self.models.get_mut(parent)?.subs[0].replace(id);
        if let Some(old) = old {
            self.remove_tree(old);
        }
        self.changed(parent);
        Some(id)
    }

    /// `Reference`: a root's references from outside (a sub-model is its parent's).
    pub fn reference(&mut self, id: BuiltModelId) {
        if let Some(m) = self.models.get_mut(id).filter(|m| m.parent.is_none()) {
            m.references += 1;
        }
    }

    /// `Dereference`: a root goes, with its sub-models, at the dereference of its last reference (or of none); the
    /// store entries of what went, to drop.
    pub fn dereference(&mut self, id: BuiltModelId) -> Vec<ModelId> {
        let Some(m) = self.models.get_mut(id).filter(|m| m.parent.is_none()) else {
            return Vec::new();
        };
        if m.references > 1 {
            m.references -= 1;
            return Vec::new();
        }
        self.remove_tree(id)
    }

    /// A model and its sub-models removed: their store entries.
    fn remove_tree(&mut self, id: BuiltModelId) -> Vec<ModelId> {
        let mut gone = Vec::new();
        let mut queue = vec![id];
        while let Some(id) = queue.pop() {
            if let Some(m) = self.models.remove(id) {
                queue.extend(m.subs.iter().flatten());
                gone.extend(m.synced.map(|(model, _)| model));
            }
        }
        gone
    }

    /// Whether `id` is a live model.
    pub fn contains(&self, id: BuiltModelId) -> bool {
        self.models.get(id).is_some()
    }

    /// `GetSubModel(index)` (None: none, or a stale model).
    pub fn sub_model(&self, id: BuiltModelId, index: u32) -> Option<BuiltModelId> {
        self.models.get(id)?.subs.get(index as usize).copied().flatten()
    }

    /// The revisions of `id` and its parents moved on: the root's draw rebuilds.
    fn changed(&mut self, id: BuiltModelId) {
        let mut at = Some(id);
        while let Some(id) = at {
            let Some(m) = self.models.get_mut(id) else { return };
            m.revision += 1;
            at = m.parent;
        }
    }

    /// `EEEffectMesh::Store`: a built mesh's set values into the vertices (colours and opacities only where the
    /// vertices have them, packed as `GEVertexArray` packs them) and the triangles (16-bit, as the polygon array's);
    /// a value past the arrays is dropped.
    pub fn store_mesh(&mut self, id: BuiltModelId, vertices: &[EeGfxMeshVertex], triangles: &[EeGfxMeshTriangle]) {
        let Some(m) = self.models.get_mut(id) else { return };
        let colored = m.colored;
        for (v, out) in vertices.iter().zip(m.vertices.iter_mut()) {
            if v.set & EE_GFX_MESH_POINT != 0 {
                out.point = [v.point.x, v.point.y, v.point.z];
            }
            if v.set & EE_GFX_MESH_NORMAL != 0 {
                out.normal = [v.normal.x, v.normal.y, v.normal.z];
            }
            if v.set & EE_GFX_MESH_COORD != 0 {
                out.uv = [v.coord.u, v.coord.v];
            }
            if colored && v.set & EE_GFX_MESH_COLOR != 0 {
                let c = v.color;
                let rgb = rgb_make(
                    float_to_long(c.red * 255.0),
                    float_to_long(c.green * 255.0),
                    float_to_long(c.blue * 255.0),
                );
                out.color = (out.color & 0xff00_0000) | rgb;
            }
            if colored && v.set & EE_GFX_MESH_OPACITY != 0 {
                out.color = ((float_to_long(v.opacity * 255.0) as u32) << 24) | (out.color & 0x00ff_ffff);
            }
        }
        for (t, out) in triangles.iter().zip(m.indices.as_chunks_mut::<3>().0) {
            if t.set != 0 {
                for (o, &i) in out.iter_mut().zip(&t.v) {
                    *o = i as u16;
                }
            }
        }
        self.changed(id);
    }

    /// Material 0's ranges: polygons from 0, vertices from 0.
    pub fn material_ranges(&mut self, id: BuiltModelId, polygons: u32, vertices: u32) {
        let Some(m) = self.models.get_mut(id) else { return };
        m.material =
            BuiltMaterial { polygon_start: 0, polygon_length: polygons, vertex_start: 0, vertex_length: vertices };
        self.changed(id);
    }

    /// The vertex count (0 for a stale model).
    pub fn vertex_count(&self, id: BuiltModelId) -> u32 {
        self.models.get(id).map_or(0, |m| m.vertices.len() as u32)
    }

    /// `GetPoint(index)` (the origin past the vertices or for a stale model).
    pub fn vertex_point(&self, id: BuiltModelId, index: u32) -> Ge3DPoint {
        let p = self.models.get(id).and_then(|m| m.vertices.get(index as usize)).map_or([0.0; 3], |v| v.point);
        Ge3DPoint { x: p[0], y: p[1], z: p[2] }
    }

    /// `SetPoint(point, index)` (none past the vertices).
    pub fn set_vertex_point(&mut self, id: BuiltModelId, index: u32, p: &Ge3DPoint) {
        let Some(v) = self.models.get_mut(id).and_then(|m| m.vertices.get_mut(index as usize)) else { return };
        v.point = [p.x, p.y, p.z];
        self.changed(id);
    }

    /// The points (and normals) of `from` copied into `to`, as many as both have.
    pub fn copy_vertices(&mut self, from: BuiltModelId, to: BuiltModelId, normals: bool) {
        let Some(source) = self.models.get(from).map(|m| m.vertices.clone()) else { return };
        let Some(m) = self.models.get_mut(to) else { return };
        for (v, s) in m.vertices.iter_mut().zip(&source) {
            v.point = s.point;
            if normals {
                v.normal = s.normal;
            }
        }
        self.changed(to);
    }

    /// `ComputeBoundingVolumes`: the box, the centre (the box's) and the radius about it, the sub-models' too.
    pub fn compute_bounds(&mut self, id: BuiltModelId) {
        let mut queue = vec![id];
        while let Some(id) = queue.pop() {
            let Some(m) = self.models.get_mut(id) else { continue };
            let points = m.points();
            m.bounds = model_geom::frame_box(&points);
            m.center = model_geom::center(std::slice::from_ref(&m.bounds));
            m.radius = model_geom::radius(m.center, &points);
            queue.extend(m.subs.iter().flatten());
            self.changed(id);
        }
    }

    /// `ComputeModelNormals`: the vertex normals from the triangles.
    pub fn compute_normals(&mut self, id: BuiltModelId) {
        let Some(m) = self.models.get_mut(id) else { return };
        let points = m.points();
        if points.is_empty() {
            return;
        }
        let indices: Vec<u32> = m.indices.iter().map(|&i| u32::from(i)).collect();
        let normals = model_geom::vertex_normals(&points, &indices);
        for (j, v) in m.vertices.iter_mut().enumerate() {
            let n = normals.get(j).copied().unwrap_or_default();
            v.normal = [n.x, n.y, n.z];
        }
        self.changed(id);
    }

    /// `GetBoundingRadius(0)` (0 for a stale model).
    pub fn bounding_radius(&self, id: BuiltModelId) -> f32 {
        self.models.get(id).map_or(0.0, |m| m.radius)
    }

    /// `GetCenter()`, `GetBoundingRadius(0)` and `GetBoundingBox(0)` (None for a stale model).
    pub fn bounding_volumes(&self, id: BuiltModelId) -> Option<ModelVolumes> {
        let m = self.models.get(id)?;
        Some(ModelVolumes {
            collision_model: m.collision.as_ref().map_or(CollisionModelId::NULL, |c| c.id),
            center: m.center,
            radius: m.radius,
            bbox: m.bounds,
        })
    }

    /// The farm used to attach its generated model to the unit. Preserve both the
    /// ground triangles and the current swaying crop geometry for the physical walk.
    pub(crate) fn farm_volumes(&mut self, id: BuiltModelId, store: &CollisionStore) -> Option<ModelVolumes> {
        self.sync_collision(id, store)?;
        self.bounding_volumes(id)
    }

    fn sync_collision(&mut self, id: BuiltModelId, store: &CollisionStore) -> Option<CollisionModelId> {
        let m = self.models.get(id)?;
        if let Some(c) = &m.collision {
            if c.revision == m.revision && c.store.shares_storage(store) && store.contains(c.id) {
                return Some(c.id);
            }
        }
        let subs = m.subs.clone();
        let sub_models = subs.into_iter().flatten().filter_map(|sub| self.sync_collision(sub, store)).collect();
        let m = self.models.get_mut(id)?;
        let model = CollisionModel {
            has_parent: m.parent.is_some(),
            center: m.center,
            lod_count: 1,
            materials: vec![CollisionMaterial {
                vertex_start: m.material.vertex_start,
                lod_ranges: vec![(m.material.polygon_start, m.material.polygon_length)],
            }],
            lod_indices: vec![m.indices.clone()],
            vertex_arrays: vec![m.points()],
            frames: vec![CollisionFrame {
                internal_transform: ee_base::math::types::GeTransformation::IDENTITY,
                radius: m.radius,
                bbox: m.bounds,
                vertex_slot: Some(0),
            }],
            sub_models,
        };
        if let Some(c) = &mut m.collision {
            if c.store.shares_storage(store) {
                c.id = store.insert_or_replace(c.id, model);
                c.revision = m.revision;
                return Some(c.id);
            }
        }
        let id = store.insert_or_replace(CollisionModelId::NULL, model);
        m.collision = Some(FarmCollision { store: store.shared(), id, revision: m.revision });
        Some(id)
    }

    /// Every vertex's texture coordinate `axis` moved by `delta`; with `keep`, the old values kept for
    /// [`Self::restore`].
    pub fn scroll(&mut self, id: BuiltModelId, axis: TexAxis, delta: f32, keep: bool) {
        let which = axis.index();
        let Some(m) = self.models.get_mut(id) else { return };
        let old = m
            .vertices
            .iter_mut()
            .map(|v| {
                let old = v.uv[which];
                v.uv[which] = old + delta;
                old
            })
            .collect();
        if keep {
            m.kept[which] = old;
        }
        self.changed(id);
    }

    /// The texture coordinates `axis` put back to what the last kept [`Self::scroll`] changed.
    pub fn restore(&mut self, id: BuiltModelId, axis: TexAxis) {
        let which = axis.index();
        let Some(m) = self.models.get_mut(id) else { return };
        for (v, &k) in m.vertices.iter_mut().zip(&m.kept[which]) {
            v.uv[which] = k;
        }
        self.changed(id);
    }

    /// `f` on the draw state a setter on `id` writes: its root's, with `id`'s sub-model path from it (empty for a
    /// root). None for a stale model.
    pub fn with_draw<R>(&mut self, id: BuiltModelId, f: impl FnOnce(&mut ModelDrawState, &[u32]) -> R) -> Option<R> {
        let mut path = Vec::new();
        let mut node = id;
        while let Some(parent) = self.models.get(node)?.parent {
            let index = self.models.get(parent)?.subs.iter().position(|&s| s == Some(node))?;
            path.push(index as u32);
            node = parent;
        }
        path.reverse();
        Some(f(&mut self.models.get_mut(node)?.draw, &path))
    }

    /// The paths of `id` and of each model below it, each with its material count (one).
    pub fn material_paths(&mut self, id: BuiltModelId) -> Vec<(Vec<u32>, usize)> {
        let Some(own) = self.with_draw(id, |_, path| path.to_vec()) else { return Vec::new() };
        let mut out = Vec::new();
        let mut queue = vec![(id, own)];
        while let Some((id, path)) = queue.pop() {
            let Some(m) = self.models.get(id) else { continue };
            for (j, sub) in m.subs.iter().enumerate() {
                if let Some(sub) = sub {
                    let mut p = path.clone();
                    p.push(j as u32);
                    queue.push((*sub, p));
                }
            }
            out.push((path, 1));
        }
        out
    }

    /// A root's store entry as its last draw left it (None: none yet, or a stale model).
    pub fn entry(&self, id: BuiltModelId) -> Option<ModelId> {
        self.models.get(id)?.synced.map(|(model, _)| model)
    }

    /// A root's store entry when it was built at the model's revision (None: none, or a change since).
    pub fn current_entry(&self, id: BuiltModelId) -> Option<ModelId> {
        let m = self.models.get(id)?;
        m.synced.filter(|&(_, at)| at == m.revision).map(|(model, _)| model)
    }

    /// A root's model as its draw walks it: its node and its sub-models', their meshes in `meshes` (made there
    /// when new). None for a stale model.
    pub fn loaded(&self, id: BuiltModelId, meshes: &mut MeshTable) -> Option<LoadedModel> {
        Some(LoadedModel { root: self.loaded_node(id, &[], meshes)? })
    }

    /// The store entry `model` holds the root's model at its revision now.
    pub fn set_entry(&mut self, id: BuiltModelId, model: ModelId) {
        if let Some(m) = self.models.get_mut(id) {
            m.synced = Some((model, m.revision));
        }
    }

    /// A root's draw state replaced by `draw` (a draw that gives the whole state: the command arrow's).
    pub fn set_draw_state(&mut self, id: BuiltModelId, draw: ModelDrawState) {
        if let Some(m) = self.models.get_mut(id) {
            m.draw = draw;
        }
    }

    /// A root's draw state (None for a stale model).
    pub fn draw_state(&self, id: BuiltModelId) -> Option<&ModelDrawState> {
        Some(&self.models.get(id)?.draw)
    }

    /// The node of `id` at `path` with its sub-models (a missing sub-model slot is skipped).
    fn loaded_node(&self, id: BuiltModelId, path: &[u32], meshes: &mut MeshTable) -> Option<LoadedNode> {
        let m = self.models.get(id)?;
        let data = m.mesh_data();
        let key = m.mesh_key(path, &data);
        let mesh = meshes.id(key.clone(), || data);
        let lods = meshes.get(mesh).map(|e| e.lods.clone()).unwrap_or_default();
        let material = LoadedMaterial {
            lod_ranges: vec![(m.material.polygon_start, m.material.polygon_length)],
            vertex_start: m.material.vertex_start,
            vertex_count: m.material.vertex_length,
            ..LoadedMaterial::default()
        };
        let b = m.bounds;
        let p = |p: Ge3DPoint| [p.x, p.y, p.z];
        let mut sub_models = Vec::new();
        for (j, sub) in m.subs.iter().enumerate() {
            if let Some(sub) = sub {
                let mut sub_path = path.to_vec();
                sub_path.push(j as u32);
                sub_models.push(self.loaded_node(*sub, &sub_path, meshes)?);
            }
        }
        Some(LoadedNode {
            mesh,
            name: key.name.clone(),
            key,
            center: p(m.center),
            frame_radii: vec![m.radius],
            frame_boxes: vec![ModelBounds { min: p(b.bottom_left_front), max: p(b.top_right_back) }],
            internal_transforms: vec![IDENTITY_TRANSFORM],
            lods,
            materials: vec![material],
            frame_count: 1,
            vertex_count: m.vertices.len() as u32,
            sub_models,
        })
    }

    /// The tests' view of a model: its name, points, normals, opacities and triangles.
    #[cfg(test)]
    pub fn view(&self, id: BuiltModelId) -> Option<BuiltView> {
        let m = self.models.get(id)?;
        Some(BuiltView {
            name: String::from_utf8_lossy(&m.name).into_owned(),
            points: m.points(),
            uvs: m.vertices.iter().map(|v| v.uv).collect(),
            normals: m
                .vertices
                .iter()
                .map(|v| ee_base::math::types::GeVector::new(v.normal[0], v.normal[1], v.normal[2]))
                .collect(),
            opacities: m
                .vertices
                .iter()
                .map(|v| if m.colored { (v.color >> 24) as f32 / 255.0 } else { 1.0 })
                .collect(),
            triangles: m.indices.as_chunks::<3>().0.iter().map(|t| t.map(u32::from)).collect(),
            subs: m.subs.clone(),
            references: m.references,
        })
    }

    /// The number of live models.
    pub fn len(&self) -> usize {
        self.models.len()
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
}

/// What the tests read of a built model ([`BuiltModels::view`]).
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub struct BuiltView {
    pub name: String,
    pub points: Vec<Ge3DPoint>,
    pub uvs: Vec<[f32; 2]>,
    pub normals: Vec<ee_base::math::types::GeVector>,
    pub opacities: Vec<f32>,
    pub triangles: Vec<[u32; 3]>,
    pub subs: Vec<Option<BuiltModelId>>,
    pub references: u32,
}

#[cfg(test)]
#[path = "built_models_tests.rs"]
mod tests;
