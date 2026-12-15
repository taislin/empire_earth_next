//! The loaded models' cache (R4.5b step 6): what `GEModelManager` and `GEModel` were, whole in Rust. A load finds a
//! model's file, stores its meshes, its record ([`ModelInfo`]) and its collision geometry, one node per model and
//! sub-model, and caches the root by name; the records that hold a model keep its [`ModelHandle`] (no address). The
//! references keep the original's counting: the cache holds one on each root and a parent one on each sub-model, and
//! a root goes when its last outside reference is given back ([`ModelCache::dereference`]).
//!
//! What the draws need of a node is here too: its meshes (the draws build the renderer's model from them, frame 0 as
//! its root's draw state's vertex edits show it), its root's draw state and the renderer entries its draws made.
//!
//! **Locks.** The table's lock is a leaf: nothing is called while it is held (the world's collision store, the
//! renderer). Loads are serialized by their own lock, held across the load as the original's critical section was.

use ee_sim::geom::model_library::{ModelCollision, ModelLibrary, ModelNode, ModelReader, ModelTable as Table};
use std::sync::Arc;

use ee_sim::geom::collision::{CollisionModelId, CollisionStore};
use ee_sim::geom::model_handle::ModelHandle;
use parking_lot::Mutex;

use crate::ge::managers::{self, NOT_FOUND, OK};
use crate::ge::model_store::{CemModel, Counts};
use crate::openformats::model_info::ModelInfo;
use crate::renderer::gltf_mesh::{LoadedMaterial, LoadedNode, ModelBounds};
use crate::renderer::model_store::{ModelDrawState, ModelId, VertexEdit};
use crate::renderer::models::{MeshData, MeshHasher, MeshKey, MeshTable, ModelVertex};

/// One loaded vertex (a standard vertex array's: no colour of its own).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Vertex {
    point: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
}

/// A node's meshes as its load stored them (never written after: the draws' edits are their draw state's).
#[derive(Debug, Default, PartialEq)]
pub struct NodeMesh {
    vertex_count: u32,
    polygon_count: u32,
    lod_count: u32,
    /// Each frame's vertex array: an index into `arrays` (a shared frame its source's; none where its source has
    /// none).
    frames: Vec<Option<usize>>,
    arrays: Vec<Vec<Vertex>>,
    /// Each level of detail's triangle indices, three per polygon (none where the file made none).
    lods: Vec<Option<Vec<u16>>>,
}

/// A draw-state vertex edit's point and texture coordinate for vertex `i` (`None` where the edit leaves it).
fn edited(edit: Option<&VertexEdit>, i: usize) -> (Option<[f32; 3]>, Option<[f32; 2]>) {
    let Some(e) = edit else { return (None, None) };
    let shown = &e.shown;
    (shown.points.as_ref().and_then(|p| p.get(i).copied()), shown.uvs.as_ref().and_then(|u| u.get(i).copied()))
}

impl NodeMesh {
    /// `AllocateInternalData` + `StoreLoaded`'s arrays: a vertex array per frame not shared (a shared frame takes
    /// the array of the frame at its offset), level 0's polygon array; then each level's polygons (a level the file
    /// makes gets its own array) and each decoded frame's points, normals and texture coordinates in its target
    /// frame's array, where the original's chunk readers stored them. Indices keep their low 16 bits.
    fn store(model: &CemModel, c: Counts, shared: &[(u32, i32)]) -> NodeMesh {
        let mut sorted = shared.to_vec();
        sorted.sort_by_key(|e| e.0);
        sorted.dedup_by_key(|e| e.0);
        let is_shared = |i: u32| sorted.binary_search_by_key(&i, |e| e.0).is_ok();
        let mut mesh =
            NodeMesh { vertex_count: c.vertex, polygon_count: c.polygon, lod_count: c.lod, ..NodeMesh::default() };
        for i in 0..c.frame {
            mesh.frames.push((!is_shared(i)).then(|| {
                mesh.arrays.push(vec![Vertex::default(); c.vertex as usize]);
                mesh.arrays.len() - 1
            }));
        }
        mesh.lods = vec![None; c.lod as usize];
        if let Some(lod0) = mesh.lods.first_mut() {
            *lod0 = Some(vec![0; c.polygon as usize * 3]);
        }
        for &(i, offset) in &sorted {
            if i >= c.frame {
                continue;
            }
            let source = (offset as u32).wrapping_add(i);
            mesh.frames[i as usize] = mesh.frames.get(source as usize).copied().flatten();
        }
        for (i, lod) in model.lods.iter().enumerate().take(c.lod as usize) {
            if let Some(count) = lod.created {
                mesh.lods[i] = Some(vec![0; count as usize * 3]);
            }
            let Some(indices) = mesh.lods[i].as_mut() else { continue };
            for (slot, &index) in indices.iter_mut().zip(&lod.indices) {
                *slot = index as u16;
            }
        }
        for frame in model.frames.iter().take(c.frame as usize) {
            let Some(array) = mesh.frames.get(frame.target as usize).copied().flatten() else { continue };
            let array = &mut mesh.arrays[array];
            for (v, p) in array.iter_mut().zip(&frame.points) {
                v.point = [p.x, p.y, p.z];
            }
            for (v, n) in array.iter_mut().zip(&frame.normals) {
                v.normal = [n.x, n.y, n.z];
            }
            for (v, uv) in array.iter_mut().zip(&frame.uvs) {
                v.uv = *uv;
            }
        }
        mesh
    }

    /// A refused node's: no frames, one level of detail without polygons.
    fn refused() -> NodeMesh {
        NodeMesh { lod_count: 1, lods: vec![None], ..NodeMesh::default() }
    }

    fn frame_array(&self, frame: usize) -> Option<&[Vertex]> {
        Some(&self.arrays[(*self.frames.get(frame)?)?])
    }

    /// The levels of detail.
    pub fn lod_count(&self) -> u32 {
        self.lod_count
    }

    /// Level `lod`'s triangle indices (none where the file made none).
    pub fn lod_indices(&self, lod: u32) -> Option<&[u16]> {
        self.lods.get(lod as usize)?.as_deref()
    }

    /// Vertex `index`'s point at `frame` (none past the frames or the vertices, or for a frame without vertices).
    pub fn point(&self, frame: usize, index: usize) -> Option<[f32; 3]> {
        self.frame_array(frame)?.get(index).map(|v| v.point)
    }

    /// Frame 0's points and texture coordinates as loaded (none without a frame-0 array): what the draws' vertex
    /// edits start from.
    pub fn frame0_vertices(&self) -> (Vec<[f32; 3]>, Vec<[f32; 2]>) {
        self.frame_array(0).unwrap_or_default().iter().map(|v| (v.point, v.uv)).unzip()
    }

    /// The mesh's key: the node's name, its sub-model path from the root, its vertex, frame and polygon counts and a
    /// hash of its centre, level and material counts, frame-0 vertices (as `edit` shows them) and level-0 indices,
    /// so models with the same names and counts (the maple and spruce trees) never share a mesh.
    fn key(&self, info: &ModelInfo, path: &[u32], edit: Option<&VertexEdit>) -> MeshKey {
        let mut hasher = MeshHasher::default();
        for c in [info.center.x, info.center.y, info.center.z] {
            hasher.write_f32(c);
        }
        hasher.write_u32(self.lod_count);
        hasher.write_u32(info.materials.len() as u32);
        if let Some(array) = self.frame_array(0) {
            hasher.write_u32(0);
            for (i, v) in array.iter().enumerate() {
                let (point, uv) = edited(edit, i);
                point.unwrap_or(v.point).into_iter().chain(v.normal).for_each(|c| hasher.write_f32(c));
                uv.unwrap_or(v.uv).into_iter().for_each(|c| hasher.write_f32(c));
            }
        }
        for &index in self.lods.first().and_then(Option::as_deref).unwrap_or_default() {
            hasher.write_u16(index);
        }
        MeshKey {
            name: info.name.clone(),
            path: path.to_vec(),
            vertices: self.vertex_count,
            frames: self.frames.len() as u32,
            polygons: self.polygon_count,
            content_hash: hasher.finish(),
        }
    }

    /// The renderer's mesh: every frame's vertices (white, as the classic's copy of a standard array), every level's
    /// indices; the draws' vertex `edit` on frame 0 and on the frames that share frame 0's array.
    pub fn data(&self, edit: Option<&VertexEdit>) -> MeshData {
        let mut data =
            MeshData { vertex_count: self.vertex_count, frame_count: self.frames.len() as u32, ..MeshData::default() };
        for (frame, array) in self.frames.iter().enumerate() {
            let mut vertices: Vec<ModelVertex> = self
                .frame_array(frame)
                .unwrap_or_default()
                .iter()
                .map(|v| ModelVertex { position: v.point, normal: v.normal, color: 0xffff_ffff, uv: v.uv })
                .collect();
            vertices.resize(self.vertex_count as usize, ModelVertex::default());
            if edit.is_some() && *array == self.frames[0] {
                for (i, v) in vertices.iter_mut().enumerate() {
                    let (point, uv) = edited(edit, i);
                    v.position = point.unwrap_or(v.position);
                    v.uv = uv.unwrap_or(v.uv);
                }
            }
            data.vertices.extend(vertices);
        }
        for lod in &self.lods {
            let start = data.indices.len() as u32;
            data.indices.extend_from_slice(lod.as_deref().unwrap_or_default());
            data.lods.push(start..data.indices.len() as u32);
        }
        data
    }

    /// The renderer's node (without its sub-models): its mesh uploaded or found again in `meshes` under `key`, its
    /// materials, bounding volumes and internal transforms from the record (the colour, opacity and texture are the
    /// loader's: white, opaque, none).
    fn loaded_node(
        &self,
        info: &ModelInfo,
        key: &MeshKey,
        edit: Option<&VertexEdit>,
        meshes: &mut MeshTable,
    ) -> LoadedNode {
        let mesh = meshes.id(key.clone(), || self.data(edit));
        let lods = meshes.get(mesh).map(|e| e.lods.clone()).unwrap_or_default();
        let materials = info
            .materials
            .iter()
            .map(|m| LoadedMaterial {
                name: m.name.clone(),
                texture_filename: m.texture_filename.clone(),
                texture_index: m.texture_index,
                lod_ranges: m.lod_ranges.clone(),
                vertex_start: m.vertex_start,
                vertex_count: m.vertex_length,
                ..LoadedMaterial::default()
            })
            .collect();
        let frame_boxes = info
            .frames
            .iter()
            .map(|f| ModelBounds {
                min: [f.bbox.bottom_left_front.x, f.bbox.bottom_left_front.y, f.bbox.bottom_left_front.z],
                max: [f.bbox.top_right_back.x, f.bbox.top_right_back.y, f.bbox.top_right_back.z],
            })
            .collect();
        LoadedNode {
            mesh,
            name: key.name.clone(),
            key: key.clone(),
            center: [info.center.x, info.center.y, info.center.z],
            frame_radii: info.frames.iter().map(|f| f.radius).collect(),
            frame_boxes,
            internal_transforms: info.frames.iter().map(|f| f.internal.m).collect(),
            lods,
            materials,
            frame_count: self.frames.len() as u32,
            vertex_count: self.vertex_count,
            sub_models: Vec::new(),
        }
    }
}

/// A root's renderer entries: its static model (registered at its load when the device was up, else at its first
/// static draw) and the entry its effects' draws sync (kept apart, so an effect draw never overwrites the static one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderEntries {
    pub static_id: Option<ModelId>,
    pub dynamic_id: Option<ModelId>,
}

/// A mesh key with what it was hashed for.
#[derive(Debug)]
struct CachedKey {
    path: Vec<u32>,
    edit: Option<VertexEdit>,
    key: MeshKey,
}

/// Renderer-owned node state attached to a shared model slot.
struct Node {
    mesh: Arc<NodeMesh>,
    render: RenderEntries,
    /// A root stored from a file (its static renderer entry can be registered at a draw).
    loaded: bool,
    /// What the draws set on this node as a root (a sub-model's setters write its root's, at its path).
    draw: ModelDrawState,
    key: Option<CachedKey>,
}

impl Drop for Node {
    fn drop(&mut self) {
        #[cfg(not(test))]
        if self.render.static_id.is_some() || self.render.dynamic_id.is_some() {
            crate::gx::ffi::with_initialized_renderer(|r| {
                for id in [self.render.static_id, self.render.dynamic_id].into_iter().flatten() {
                    r.unregister_model(id);
                }
            });
        }
    }
}

fn draw_data(node: &ModelNode) -> &Node {
    node.draw_data.downcast_ref().expect("renderer model")
}
fn draw_data_mut(node: &mut ModelNode) -> &mut Node {
    node.draw_data.downcast_mut().expect("renderer model")
}

/// `h`'s root and `h`'s sub-model path from it (empty for a root). A parent that does not list its child ends
/// the walk there.
fn root_path(table: &Table, h: ModelHandle) -> Option<(ModelHandle, Vec<u32>)> {
    let mut path = Vec::new();
    let mut node = h;
    while let Some(parent) = table.get(node)?.parent {
        let Some(index) = table.get(parent)?.subs.iter().position(|&s| s == Some(node)) else { break };
        path.push(index as u32);
        node = parent;
    }
    path.reverse();
    Some((node, path))
}

/// The loaded models' cache.
pub struct ModelCache {
    /// Serializes the loads (the original's critical section around `LoadModel`).
    loading: Mutex<()>,
    table: ModelLibrary,
}

impl Default for ModelCache {
    fn default() -> Self {
        ModelCache::new()
    }
}

/// The dump's heading.
const DUMP_HEADER: &[u8] = b"\n\n*********Model Manager - Current Loaded Files In Memory*********\n\n";

impl ModelCache {
    pub const fn new() -> ModelCache {
        ModelCache { loading: Mutex::new(()), table: ModelLibrary::new() }
    }

    /// `LoadModel(name, shared)`: the cached root named `name`, else the model found on `path` (the data path's
    /// `FSPath`) with the frames it shares (frame -> offset to the frame whose vertices it uses), stored and cached;
    /// None when no file is found or the stored model is refused.
    pub fn load(
        &self,
        collision: &CollisionStore,
        path: usize,
        name: &[u8],
        shared: &[(u32, i32)],
    ) -> Option<ModelHandle> {
        let _loading = self.loading.lock();
        if let Some(&h) = self.table.read().by_name.get(name) {
            return Some(h);
        }
        let (found, model) = crate::openformats::find::find_model_in_path(path, name, shared);
        let model = model.filter(|_| found == OK)?;
        self.store(collision, name, &model, shared)
    }

    /// A decoded model stored and cached as `name` (its nodes, their collision geometry, its record and, with the
    /// graphics device up, its renderer entry); None (nothing kept) when the model is refused.
    pub fn store(
        &self,
        collision: &CollisionStore,
        name: &[u8],
        model: &CemModel,
        shared: &[(u32, i32)],
    ) -> Option<ModelHandle> {
        let mut built = Vec::new();
        if model.counts.is_some() {
            store_collision(collision, model, shared, false, &mut built);
        } else {
            built.push(BuiltNode::refused());
        }
        if model.result != OK {
            return None;
        }
        let info = ModelInfo::from_cem(model, shared);
        // a loaded root's static renderer entry when the device is up (else its first static draw registers it; the
        // headless simulation, which never draws, never holds one)
        #[cfg(not(test))]
        let static_id = model
            .counts
            .and_then(|_| crate::gx::ffi::with_active_renderer(|r| r.register_cem_model(model, shared)).flatten());
        #[cfg(test)]
        let static_id = None;
        let mut table = self.table.write();
        let root = insert_nodes(&mut table, &mut built.into_iter(), &info, None, model);
        if let Some(node) = table.get_mut(root).map(draw_data_mut) {
            node.render.static_id = static_id;
            node.loaded = model.counts.is_some();
        }
        table.by_name.insert(name.to_vec(), root);
        Some(root)
    }

    /// `obj->Reference()`.
    pub fn reference(&self, h: ModelHandle) {
        self.table.owner().reference(h);
    }

    /// `GEModel::Dereference`: one reference given back while others remain; at the last outside reference (the
    /// cache holds one on a root) the root leaves the cache and goes.
    pub fn dereference(&self, h: ModelHandle) {
        self.table.owner().dereference(h);
    }

    /// `RemoveModel(h)`: the root `h` uncached and released when the cache holds its last reference; `NOT_FOUND`
    /// when it is not cached, else the decision's result.
    pub fn remove(&self, h: ModelHandle) -> i32 {
        match self.table.remove(h) {
            Some(true) => OK,
            Some(false) => managers::IN_USE,
            None => NOT_FOUND,
        }
    }

    /// `RemoveAllModels`: every cached root no one else holds released and uncached, in name order; `OK`, or the
    /// last refusal's result.
    pub fn remove_all(&self) -> i32 {
        if self.table.remove_all() {
            OK
        } else {
            managers::IN_USE
        }
    }

    /// `DumpAllLoadedMedia`'s text: the heading, then a line per cached model with its reference count.
    pub fn dump_text(&self) -> Vec<u8> {
        let table = self.table.read();
        let mut text = DUMP_HEADER.to_vec();
        for (name, &h) in &table.by_name {
            let count = table.get(h).map_or(0, |n| n.references) as i32;
            let mut line = managers::dump_line("model", name, count);
            line.pop(); // its NUL
            text.extend(line);
        }
        text
    }

    /// The node's record (its facts as loaded); None for a stale handle.
    pub fn info(&self, h: ModelHandle) -> Option<Arc<ModelInfo>> {
        self.table.read().get(h).map(|n| Arc::clone(&n.info))
    }

    /// Shared read access to the exact immutable nodes used by this cache.
    pub fn model_reader(&self) -> ModelReader {
        self.table.reader()
    }

    /// The node's meshes; None for a stale handle.
    pub fn mesh(&self, h: ModelHandle) -> Option<Arc<NodeMesh>> {
        self.table.read().get(h).map(|n| Arc::clone(&draw_data(n).mesh))
    }

    /// `GetParentModel()`.
    pub fn parent(&self, h: ModelHandle) -> Option<ModelHandle> {
        self.table.read().get(h).and_then(|n| n.parent)
    }

    /// `mSubModels`: the sub-model slots (none for an empty one).
    pub fn sub_models(&self, h: ModelHandle) -> Vec<Option<ModelHandle>> {
        self.table.read().get(h).map(|n| n.subs.clone()).unwrap_or_default()
    }

    /// `GetSubModel(i)`.
    pub fn sub_model(&self, h: ModelHandle, i: u32) -> Option<ModelHandle> {
        self.table.read().get(h).and_then(|n| n.subs.get(i as usize).copied().flatten())
    }

    /// The node's collision geometry in the world's store (NULL for none or a stale handle).
    pub fn collision_id(&self, h: ModelHandle) -> CollisionModelId {
        self.table.read().get(h).map_or(CollisionModelId::NULL, ModelNode::collision_id)
    }

    /// `mReferenceCount` (0 for a stale handle).
    pub fn references(&self, h: ModelHandle) -> u32 {
        self.table.read().get(h).map_or(0, |n| n.references)
    }

    /// Whether the handle is a live node.
    pub fn is_live(&self, h: ModelHandle) -> bool {
        self.table.read().get(h).is_some()
    }

    /// `f` on the draw state a setter on `h` writes: its root's, with `h`'s sub-model path from it (empty for a
    /// root); None for a stale handle.
    pub fn with_root_draw<R>(&self, h: ModelHandle, f: impl FnOnce(&mut ModelDrawState, &[u32]) -> R) -> Option<R> {
        let mut table = self.table.write();
        let (root, path) = root_path(&table, h)?;
        Some(f(&mut draw_data_mut(table.get_mut(root)?).draw, &path))
    }

    /// The root's renderer entries; None for a stale handle.
    pub fn render_entries(&self, h: ModelHandle) -> Option<RenderEntries> {
        self.table.read().get(h).map(|n| draw_data(n).render)
    }

    /// The root's renderer entries set.
    pub fn set_render_entries(&self, h: ModelHandle, entries: RenderEntries) {
        if let Some(n) = self.table.write().get_mut(h) {
            draw_data_mut(n).render = entries;
        }
    }

    /// What a draw of the root `h` needs from the cache: its draw state and renderer entries, and with `nodes`, every
    /// node of its hierarchy in the walk's order (the root, then breadth first by slot), each with its mesh key
    /// (cached on the node for the path and vertex edit it was hashed with). None for a stale handle.
    pub fn draw_view(&self, h: ModelHandle, nodes: bool) -> Option<DrawView> {
        let mut table = self.table.write();
        let root = draw_data(table.get(h)?);
        let (draw, render, loaded) = (root.draw.clone(), root.render, root.loaded);
        let mut view = DrawView { draw, render, loaded, nodes: Vec::new() };
        if !nodes {
            return Some(view);
        }
        let mut queue = vec![(h, None, Vec::new())];
        let mut at = 0;
        while at < queue.len() {
            let (node_h, parent, path) = queue[at].clone();
            let edit = view.draw.vertex_edit(&path);
            let Some(node) = table.get_mut(node_h) else {
                at += 1;
                continue;
            };
            let info = Arc::clone(&node.info);
            let draw_node = draw_data_mut(node);
            let cached =
                draw_node.key.as_ref().filter(|c| c.path == path && c.edit.as_ref() == edit).map(|c| c.key.clone());
            let key = cached.unwrap_or_else(|| {
                let key = draw_node.mesh.key(&info, &path, edit);
                draw_node.key = Some(CachedKey { path: path.clone(), edit: edit.cloned(), key: key.clone() });
                key
            });
            let index = view.nodes.len();
            view.nodes.push(DrawNode { parent, path: path.clone(), key, info, mesh: Arc::clone(&draw_node.mesh) });
            for (i, sub) in node.subs.iter().enumerate() {
                if let Some(sub) = sub {
                    let mut sub_path = path.clone();
                    sub_path.push(i as u32);
                    queue.push((*sub, Some(index), sub_path));
                }
            }
            at += 1;
        }
        Some(view)
    }
}

/// What a draw of a root needs ([`ModelCache::draw_view`]).
pub struct DrawView {
    pub draw: ModelDrawState,
    pub render: RenderEntries,
    /// A root stored from a file: its static renderer entry can be registered at a static draw.
    pub loaded: bool,
    pub nodes: Vec<DrawNode>,
}

/// One node of a drawn hierarchy: its parent's index in the walk, its path, its mesh key, record and meshes.
pub struct DrawNode {
    pub parent: Option<usize>,
    pub path: Vec<u32>,
    pub key: MeshKey,
    info: Arc<ModelInfo>,
    mesh: Arc<NodeMesh>,
}

impl DrawView {
    /// The mesh keys of the nodes, in the walk's order.
    pub fn keys(&self) -> Vec<MeshKey> {
        self.nodes.iter().map(|n| n.key.clone()).collect()
    }

    /// The renderer's model of the hierarchy, its meshes uploaded or found again in `meshes` (each node's frame 0 as
    /// the draw state's vertex edits show it); None without nodes.
    pub fn loaded_model(&self, meshes: &mut MeshTable) -> Option<crate::renderer::gltf_mesh::LoadedModel> {
        let mut built: Vec<Option<LoadedNode>> = self
            .nodes
            .iter()
            .map(|n| Some(n.mesh.loaded_node(&n.info, &n.key, self.draw.vertex_edit(&n.path), meshes)))
            .collect();
        for at in (1..built.len()).rev() {
            if let Some(mut child) = built[at].take() {
                child.sub_models.reverse();
                if let Some(parent) = self.nodes[at].parent.and_then(|p| built[p].as_mut()) {
                    parent.sub_models.push(child);
                }
            }
        }
        let mut root = built.first_mut()?.take()?;
        root.sub_models.reverse();
        Some(crate::renderer::gltf_mesh::LoadedModel { root })
    }
}

/// A node built by a store, before its insertion: its meshes and collision geometry (children first, as stored).
struct BuiltNode {
    mesh: NodeMesh,
    collision: Option<ModelCollision>,
}

impl BuiltNode {
    fn refused() -> Self {
        Self { mesh: NodeMesh::refused(), collision: None }
    }
}

/// The collision geometry of `model` and of its sub-models (theirs first, each inserted into the world's store as the
/// original's stores did), the nodes' meshes pushed in that order; the model's own collision id.
fn store_collision(
    store: &CollisionStore,
    model: &CemModel,
    shared: &[(u32, i32)],
    has_parent: bool,
    built: &mut Vec<BuiltNode>,
) -> CollisionModelId {
    // (the original's sub-model beyond the slots its counts made was stored, then held by nothing: none is made)
    let Some(c) = model.counts else {
        built.push(BuiltNode::refused());
        return CollisionModelId::NULL;
    };
    let at = built.len();
    built.push(BuiltNode { mesh: NodeMesh::store(model, c, shared), collision: None });
    let mut sub_ids = vec![CollisionModelId::NULL; c.sub_model as usize];
    for (i, sub) in model.sub_models.iter().enumerate().take(c.sub_model as usize) {
        sub_ids[i] = store_collision(store, sub, shared, true, built);
    }
    built[at].collision = crate::openformats::find::cem_to_collision_model(model, shared, has_parent, sub_ids)
        .map(|collision| ModelCollision::insert(store, collision));
    built[at].collision.as_ref().map_or(CollisionModelId::NULL, ModelCollision::id)
}

/// The nodes of `model` inserted (from `built`, in [`store_collision`]'s order), each with its record's node; the
/// model's handle. A sub-model holds its parent's reference, a root the cache's.
fn insert_nodes(
    table: &mut Table,
    built: &mut impl Iterator<Item = BuiltNode>,
    info: &Arc<ModelInfo>,
    parent: Option<ModelHandle>,
    model: &CemModel,
) -> ModelHandle {
    let BuiltNode { mesh, collision } = built.next().expect("a node per stored model");
    let slots = model.counts.map_or(0, |c| c.sub_model as usize);
    let h = table.insert(ModelNode {
        info: Arc::clone(info),
        parent,
        subs: vec![None; slots],
        references: 1,
        collision,
        draw_data: Box::new(Node {
            mesh: Arc::new(mesh),
            render: RenderEntries::default(),
            loaded: false,
            draw: ModelDrawState::default(),
            key: None,
        }),
    });
    if model.counts.is_some() {
        for (i, sub) in model.sub_models.iter().enumerate().take(slots) {
            let sub_info = info.sub_model(i).cloned().unwrap_or_else(ModelInfo::constructed);
            let sub_h = insert_nodes(table, built, &sub_info, Some(h), sub);
            table.get_mut(h).expect("a live node").subs[i] = Some(sub_h);
        }
    }
    h
}

/// A placed model (`GEPhysicalModel`: a unit's or a picked object's): its location, its model (referenced while
/// placed), its scale and its frame.
#[derive(Clone, Copy, Debug)]
pub struct PlacedModel {
    pub location: ee_base::math::types::GeTransformation,
    pub model: Option<ModelHandle>,
    pub scale: f32,
    pub frame: u32,
}

impl PlacedModel {
    /// `GEPhysicalModel::Intersects(viewport, orthographic)`: whether the placed model can be visible in the viewport
    /// (`physical::model_visible`: its bounding sphere against the planes, or its box against the orthographic
    /// rectangle), at its frame's internal transform, bounding radius and box (the model's record). None without a
    /// live model.
    pub fn visible(&self, viewport: &crate::geval::viewport::GeViewport, orthographic: bool) -> Option<bool> {
        let info = cache().info(self.model?)?;
        Some(crate::ge::physical::frame_visible(&self.location, self.scale, &info, self.frame, viewport, orthographic))
    }
}

/// `GEPhysicalModel::SetModel` (and its constructor's and destructor's): the model in `slot` given back
/// (`Dereference`), `model` kept and referenced (none for none). The new model's collision geometry (NULL for none).
pub fn set_placed_model(slot: &mut Option<ModelHandle>, model: Option<ModelHandle>) -> CollisionModelId {
    cache().table.owner().set_placed_model(slot, model)
}

/// The game's model cache (was `gModelManager`: the one manager the game made at its start-up). The tests' threads
/// each have their own.
#[cfg(not(test))]
pub fn cache() -> &'static ModelCache {
    static CACHE: ModelCache = ModelCache::new();
    &CACHE
}

#[cfg(test)]
pub fn cache() -> &'static ModelCache {
    thread_local! {
        static CACHE: &'static ModelCache = Box::leak(Box::new(ModelCache::new()));
    }
    CACHE.with(|c| *c)
}

#[cfg(test)]
#[path = "model_cache_tests.rs"]
pub(crate) mod tests;
