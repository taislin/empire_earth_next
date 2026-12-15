//! Renderer-owned model description store and pure safe Rust hierarchy walk (R4.1b,
//! `docs/progress/renderer-simplification-plan.md`).
//!
//! Stores complete [`LoadedModel`] hierarchies (nodes, local transforms, materials, LOD ranges, bounding volumes, and
//! preloaded [`MeshId`]s) keyed by generational [`ModelId`].
//! Walking a model computes world transforms, frustum/orthographic visibility, root LOD selection, frame tweening, and
//! material properties directly from [`LoadedNode`] (with instance-level [`ModelDrawState`] and sparse
//! [`NodeOverride`]s supplied by the caller).

use std::collections::{HashSet, VecDeque};

use crate::geval::viewport::GeViewport;

use super::gltf_mesh::{LoadedModel, LoadedNode, ModelBounds};
use super::ids::{Id, Table};
use super::models::{level_of_detail, MeshId, MeshKey, MeshTable, ModelDraws, ModelPiece, ModelState, StageOp};
use super::terrain::multiply;
use super::textures::{AnimatedTextures, MaterialTexture, TextureStage};

/// Typed id of a [`LoadedModel`] inside [`ModelStore`].
pub type ModelId = Id<LoadedModel>;

/// One camera-space frustum plane (a point on the plane and its inward-pointing normal).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewPlane {
    pub point: [f32; 3],
    pub normal: [f32; 3],
}

impl ViewPlane {
    /// Whether `point` is on or above the plane (`(point - self.point) · normal >= 0`), matching
    /// `GePlane::is_point_on_or_above`.
    #[inline]
    pub fn is_on_or_above(&self, point: [f32; 3]) -> bool {
        let dx = point[0] - self.point[0];
        let dy = point[1] - self.point[1];
        let dz = point[2] - self.point[2];
        dx * self.normal[0] + dy * self.normal[1] + dz * self.normal[2] >= 0.0
    }
}

/// Camera and viewport frustum parameters used by the renderer-owned model walk for visibility culling and LOD screen
/// size calculation (matching `ge/rastobj.rs`'s `perspective_visible`, `orthographic_visible`, and `pixel_size`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelView {
    pub camera_inverse: [[f32; 4]; 4],
    pub front_clip: f32,
    pub rear_clip: f32,
    pub left_plane: ViewPlane,
    pub right_plane: ViewPlane,
    pub top_plane: ViewPlane,
    pub bottom_plane: ViewPlane,
    /// `[left, top, right, bottom]` orthographic rectangle.
    pub ortho_rect: [f32; 4],
    pub y_clipping_plane: f32,
    pub perspective_scale: f32,
    pub orthographic_scale: f32,
    pub half_width: f32,
    pub view_width: f32,
    pub orthographic: bool,
}

impl Default for ModelView {
    fn default() -> Self {
        Self {
            camera_inverse: super::gltf_mesh::IDENTITY_TRANSFORM,
            front_clip: 0.1,
            rear_clip: 10000.0,
            left_plane: ViewPlane { point: [0.0; 3], normal: [1.0, 1.0, 0.0] },
            right_plane: ViewPlane { point: [0.0; 3], normal: [-1.0, 1.0, 0.0] },
            top_plane: ViewPlane { point: [0.0; 3], normal: [0.0, 1.0, -1.0] },
            bottom_plane: ViewPlane { point: [0.0; 3], normal: [0.0, 1.0, 1.0] },
            ortho_rect: [-100.0, 100.0, 100.0, -100.0],
            y_clipping_plane: -1.0,
            perspective_scale: 1.0,
            orthographic_scale: 1.0,
            half_width: 400.0,
            view_width: 800.0,
            orthographic: false,
        }
    }
}

impl ModelView {
    /// Builds a [`ModelView`] from a [`GeViewport`] and projection mode.
    pub fn from_viewport(v: &GeViewport, orthographic: bool) -> Self {
        let plane = |p: ee_base::math::types::Ge3DPlane| ViewPlane {
            point: [p.point.x, p.point.y, p.point.z],
            normal: [p.normal.x, p.normal.y, p.normal.z],
        };
        let r = v.view_rectangle;
        let o = v.orthographic_rectangle;
        Self {
            camera_inverse: v.camera_inverse.m,
            front_clip: v.front_clipping_distance,
            rear_clip: v.rear_clipping_distance,
            left_plane: plane(v.left_plane),
            right_plane: plane(v.right_plane),
            top_plane: plane(v.top_plane),
            bottom_plane: plane(v.bottom_plane),
            ortho_rect: [o.left, o.top, o.right, o.bottom],
            y_clipping_plane: v.y_clipping_plane,
            perspective_scale: v.perspective_scale,
            orthographic_scale: v.orthographic_scale,
            half_width: v.half_width,
            view_width: r.right - r.left,
            orthographic,
        }
    }

    /// Transforms a model-space point through `world` then `camera_inverse`.
    #[inline]
    fn camera_point(&self, transform: &[[f32; 4]; 4], point: [f32; 3]) -> [f32; 3] {
        apply_point(&self.camera_inverse, apply_point(transform, point))
    }

    /// Perspective sphere-vs-frustum test matching `EeGeRasterizer::perspective_visible`.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn perspective_visible(&self, center: [f32; 3], radius: f32, scale: f32, transform: &[[f32; 4]; 4]) -> bool {
        let cam = self.camera_point(transform, center);
        let r = radius * scale;
        if !(cam[1] + r >= self.front_clip) || !(cam[1] - r <= self.rear_clip) {
            return false;
        }
        let planes = [self.left_plane, self.right_plane, self.top_plane, self.bottom_plane];
        for plane in planes {
            let pt = [cam[0] + plane.normal[0] * r, cam[1] + plane.normal[1] * r, cam[2] + plane.normal[2] * r];
            if !plane.is_on_or_above(pt) {
                return false;
            }
        }
        true
    }

    /// Orthographic box-vs-bounds test matching `EeGeRasterizer::orthographic_visible`.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn orthographic_visible(&self, bounds: ModelBounds, transform: &[[f32; 4]; 4]) -> bool {
        let camera = multiply(&self.camera_inverse, transform);
        let (lo, hi) = transform_bounds(bounds, &camera);
        let [left, rect_top, right, rect_bottom] = self.ortho_rect;
        let y_clip = -self.y_clipping_plane;
        let top = rect_top * y_clip;
        let bottom = rect_bottom * y_clip;
        let tests =
            [(lo[1], hi[1], self.front_clip, self.rear_clip), (lo[0], hi[0], left, right), (lo[2], hi[2], bottom, top)];
        for (low, high, minimum, maximum) in tests {
            if !(high >= minimum) || !(low <= maximum) {
                return false;
            }
        }
        true
    }

    /// Visibility test for `node` at `current_frame`, `scale`, and `transform`.
    pub fn node_visible(&self, node: &LoadedNode, current_frame: u32, scale: f32, transform: &[[f32; 4]; 4]) -> bool {
        if self.orthographic {
            self.orthographic_visible(node.frame_box(current_frame), transform)
        } else {
            self.perspective_visible(node.center, node.frame_radius(current_frame), scale, transform)
        }
    }

    /// Projected screen width in pixels of `node`'s frame-0 bounding sphere (matching `EeGeRasterizer::pixel_size`).
    pub fn pixel_size(&self, node: &LoadedNode, transform: &[[f32; 4]; 4], scale: f32) -> f32 {
        let mut cam = self.camera_point(transform, node.center);
        let radius = node.frame_radius(0) * scale;
        let x = cam[0];
        cam[0] = x - radius;
        let mut width;
        if !self.orthographic {
            let (px, w) = (cam[0] * self.perspective_scale, cam[1]);
            let left = if w != 0.0 { px / w } else { 0.0 };
            cam[0] = x + radius;
            let (px, w) = (cam[0] * self.perspective_scale, cam[1]);
            width = if w != 0.0 { px / w - left } else { 0.0 };
        } else {
            let left = cam[0] * self.orthographic_scale;
            cam[0] = x + radius;
            width = cam[0] * self.orthographic_scale - left;
        }
        if width >= 0.0 {
            width *= self.half_width;
        } else {
            width = self.half_width * 2.0;
        }
        width
    }
}

/// Applies a row-major 4x4 affine transform to a 3D point (matching `GeTransformation::apply_point` arithmetic order).
#[inline]
fn apply_point(m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 3] {
    [
        p[2] * m[0][2] + p[1] * m[0][1] + p[0] * m[0][0] + m[0][3],
        p[0] * m[1][0] + p[2] * m[1][2] + p[1] * m[1][1] + m[1][3],
        p[0] * m[2][0] + p[2] * m[2][2] + p[1] * m[2][1] + m[2][3],
    ]
}

/// Transforms an axis-aligned bounding box by `t`, returning `(min, max)` matching `GeBoundingBox::transform`.
fn transform_bounds(bounds: ModelBounds, t: &[[f32; 4]; 4]) -> ([f32; 3], [f32; 3]) {
    let (a, b) = (bounds.min, bounds.max);
    let corners = [
        [a[0], a[1], a[2]],
        [b[0], a[1], a[2]],
        [a[0], b[1], a[2]],
        [a[0], a[1], b[2]],
        [b[0], b[1], b[2]],
        [a[0], b[1], b[2]],
        [b[0], a[1], b[2]],
        [b[0], b[1], a[2]],
    ];
    let mut minimum = [0.0f32; 3];
    let mut maximum = [0.0f32; 3];
    for (index, corner) in corners.into_iter().enumerate() {
        let p = apply_point(t, corner);
        if index == 0 {
            minimum = p;
            maximum = p;
            continue;
        }
        if minimum[0] > p[0] {
            minimum[0] = p[0];
        } else if maximum[0] < p[0] {
            maximum[0] = p[0];
        }
        if p[1] < minimum[1] {
            minimum[1] = p[1];
        } else if p[1] > maximum[1] {
            maximum[1] = p[1];
        }
        if p[2] < minimum[2] {
            minimum[2] = p[2];
        } else if p[2] > maximum[2] {
            maximum[2] = p[2];
        }
    }
    (minimum, maximum)
}

/// Per-material runtime override applied during a [`ModelStore`] walk (unset fields fall back to [`LoadedMaterial`]).
/// The texture's stage comes with the texture ([`TextureStage`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MaterialDrawOverride {
    /// When `Some`, replaces the material's default texture (use `Some(None)` to force untextured).
    pub texture: Option<Option<MaterialTexture>>,
    pub diffuse: Option<[f32; 3]>,
    pub opacity: Option<f32>,
    pub specular: Option<[f32; 3]>,
    pub specular_power: Option<f32>,
}

/// Computes a node's local graphics transform matching `GEModel::PrepareTransforms`:
/// `post * scale3x3(internal * pre, scale)` (keeping translation unscaled before `post`).
pub fn compose_graphics_transform(
    internal: &[[f32; 4]; 4],
    pre: Option<&[[f32; 4]; 4]>,
    post: Option<&[[f32; 4]; 4]>,
    scale: f32,
) -> [[f32; 4]; 4] {
    let mut t = match pre {
        Some(p) => multiply(internal, p),
        None => *internal,
    };
    if scale != 1.0 {
        for row in &mut t[..3] {
            row[0] *= scale;
            row[1] *= scale;
            row[2] *= scale;
        }
    }
    t[3] = [0.0, 0.0, 0.0, 1.0];
    match post {
        Some(p) => multiply(p, &t),
        None => t,
    }
}

/// Optional per-submodel runtime override inside [`ModelDrawState`], addressed by child index path from the root
/// (e.g. `&[0]` for the first sub-model, `&[0, 2]` for its third child).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NodeOverride {
    pub path: Vec<u32>,
    /// Optional pre-model transform (e.g. turret yaw, wheel pitch), composed as `post * scale3x3(internal * pre)`.
    pub pre_transform: Option<[[f32; 4]; 4]>,
    /// Optional post-model transform (e.g. gate sub-model offset).
    pub post_transform: Option<[[f32; 4]; 4]>,
    /// Optional explicit local graphics transform (overrides [`compose_graphics_transform`] when set).
    pub transform: Option<[[f32; 4]; 4]>,
    /// Optional replacement of frame 0's internal transform (the tracer beam's sub-models stretched along the beam,
    /// `EEE3DTracerBeam::DrawPass6`); other frames keep [`LoadedNode::internal_transform`].
    pub internal_frame0: Option<[[f32; 4]; 4]>,
    pub scale: Option<f32>,
    /// Opacity, frames and fraction set on this node: they reach its own sub-models as the root's reach every node
    /// (`SetOpacity`, `SetGraphicsCurrentFrame`, ... recurse through the sub-models).
    pub opacity: Option<f32>,
    pub current_frame: Option<u32>,
    pub next_frame: Option<u32>,
    pub fraction: Option<f32>,
    pub materials: Vec<MaterialDrawOverride>,
}

/// Instance-level per-frame draw state for one draw of a [`LoadedModel`] in [`ModelStore`].
///
/// Supplies the instance's world (post-model) transform, optional pre-model transform, scale, opacity, animation
/// frame/tween state, root material overrides, and sparse per-submodel overrides (`node_overrides`). Animation frames
/// and opacity propagate automatically down the hierarchy, and each node's local transform is computed directly from
/// [`LoadedNode::internal_transform`] via [`compose_graphics_transform`] in pure safe Rust.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelDrawState {
    /// Optional world (post-model) transform for the root node (`IDENTITY` when `None`).
    pub world_transform: Option<[[f32; 4]; 4]>,
    /// Optional pre-model transform for the root node (`IDENTITY` when `None`).
    pub pre_transform: Option<[[f32; 4]; 4]>,
    /// Optional explicit root graphics transform (overrides [`compose_graphics_transform`] when set).
    pub root_transform: Option<[[f32; 4]; 4]>,
    /// Uniform scale applied to the root node (sub-models inherit via parent transform and scale).
    pub scale: f32,
    /// Instance opacity propagated to all nodes unless overridden in [`NodeOverride`].
    pub opacity: f32,
    /// Current animation frame propagated to all nodes unless overridden in [`NodeOverride`].
    pub current_frame: u32,
    /// Next animation frame for tweening, propagated to all nodes unless overridden in [`NodeOverride`].
    pub next_frame: u32,
    /// Frame interpolation fraction `[0, 1]`, propagated to all nodes unless overridden in [`NodeOverride`].
    pub fraction: f32,
    /// Material overrides for the root node.
    pub materials: Vec<MaterialDrawOverride>,
    /// Sparse per-submodel overrides (empty for standard units/buildings/effects without per-part overrides).
    pub node_overrides: Vec<NodeOverride>,
    /// Frame 0's vertices as the draws edited them (the effects' texture-coordinate scrolls, the tracer beam's
    /// stretch), by node (the root's path `[]` included); empty for every model the draws leave as loaded.
    pub vertex_edits: Vec<VertexEdit>,
}

/// A node's frame-0 vertices as the draws edited them: its points and texture coordinates in place of the loaded
/// mesh's (`None`: the loaded ones), and what an edit made with [`ModelDrawState::push_vertex_edit`] replaced, which
/// [`ModelDrawState::pop_vertex_edit`] gives back. The original wrote these into the model's vertex array; a mesh
/// built from the model applies them to frame 0 and to every frame that shares frame 0's vertices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VertexEdit {
    pub path: Vec<u32>,
    /// What a mesh built from the node shows.
    pub shown: EditedVertices,
    saved: Option<EditedVertices>,
}

/// Frame-0 points and texture coordinates in place of the loaded mesh's (`None`: the loaded ones).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EditedVertices {
    pub points: Option<Vec<[f32; 3]>>,
    pub uvs: Option<Vec<[f32; 2]>>,
}

impl EditedVertices {
    fn is_empty(&self) -> bool {
        self.points.is_none() && self.uvs.is_none()
    }
}

impl Default for ModelDrawState {
    fn default() -> Self {
        Self {
            world_transform: None,
            pre_transform: None,
            root_transform: None,
            scale: 1.0,
            opacity: 1.0,
            current_frame: 0,
            next_frame: 0,
            fraction: 0.0,
            materials: Vec::new(),
            node_overrides: Vec::new(),
            vertex_edits: Vec::new(),
        }
    }
}

/// `t` unless it is the identity (`None`: the walk composes without it, as the draws always did).
fn unless_identity(t: [[f32; 4]; 4]) -> Option<[[f32; 4]; 4]> {
    (t != super::gltf_mesh::IDENTITY_TRANSFORM).then_some(t)
}

/// The per-frame setters of a model's draw (the raster table's `model_transform`, `model_frame`, ...), each on the
/// node at `path` (`[]`: the root). They keep the original's semantics: a value set stays until it is set again, and
/// the opacity, frames and fraction set on a node reach its sub-models (dropping what was set on one of them before).
impl ModelDrawState {
    /// The node override at `path` (made when missing). `path` is not empty.
    pub fn node_mut(&mut self, path: &[u32]) -> &mut NodeOverride {
        debug_assert!(!path.is_empty());
        let at = match self.node_overrides.iter().position(|o| o.path == path) {
            Some(at) => at,
            None => {
                self.node_overrides.push(NodeOverride { path: path.to_vec(), ..NodeOverride::default() });
                self.node_overrides.len() - 1
            }
        };
        &mut self.node_overrides[at]
    }

    /// The node override at `path`, when one was made.
    pub fn node(&self, path: &[u32]) -> Option<&NodeOverride> {
        self.node_overrides.iter().find(|o| o.path == path)
    }

    /// The overrides below `path` (not `path`'s own).
    fn below<'a>(&'a mut self, path: &'a [u32]) -> impl Iterator<Item = &'a mut NodeOverride> + 'a {
        self.node_overrides.iter_mut().filter(move |o| o.path.len() > path.len() && o.path.starts_with(path))
    }

    /// `SetGraphicsPostModelTransform`.
    pub fn set_post(&mut self, path: &[u32], t: [[f32; 4]; 4]) {
        if path.is_empty() {
            self.world_transform = unless_identity(t);
        } else {
            self.node_mut(path).post_transform = unless_identity(t);
        }
    }

    /// The post-model transform set at `path` (`None`: none set, or the identity).
    pub fn post(&self, path: &[u32]) -> Option<[[f32; 4]; 4]> {
        if path.is_empty() {
            self.world_transform
        } else {
            self.node(path).and_then(|o| o.post_transform)
        }
    }

    /// `SetGraphicsPreModelTransform`.
    pub fn set_pre(&mut self, path: &[u32], t: [[f32; 4]; 4]) {
        if path.is_empty() {
            self.pre_transform = unless_identity(t);
        } else {
            self.node_mut(path).pre_transform = unless_identity(t);
        }
    }

    /// `SetGraphicsScale` (a sub-model's own; the root's reaches its sub-models through its transform).
    pub fn set_scale(&mut self, path: &[u32], scale: f32) {
        if path.is_empty() {
            self.scale = scale;
        } else {
            self.node_mut(path).scale = (scale != 1.0).then_some(scale);
        }
    }

    /// `SetOpacity` (on the sub-models too).
    pub fn set_opacity(&mut self, path: &[u32], opacity: f32) {
        self.below(path).for_each(|o| o.opacity = None);
        if path.is_empty() {
            self.opacity = opacity;
        } else {
            self.node_mut(path).opacity = Some(opacity);
        }
    }

    /// `SetGraphicsCurrentFrame` (on the sub-models too).
    pub fn set_frame(&mut self, path: &[u32], frame: u32) {
        self.below(path).for_each(|o| o.current_frame = None);
        if path.is_empty() {
            self.current_frame = frame;
        } else {
            self.node_mut(path).current_frame = Some(frame);
        }
    }

    /// `SetGraphicsNextFrame`, then `SetFractionalFramePosition` (both on the sub-models too).
    pub fn set_tween(&mut self, path: &[u32], next: u32, fraction: f32) {
        self.below(path).for_each(|o| (o.next_frame, o.fraction) = (None, None));
        if path.is_empty() {
            (self.next_frame, self.fraction) = (next, fraction);
        } else {
            let o = self.node_mut(path);
            (o.next_frame, o.fraction) = (Some(next), Some(fraction));
        }
    }

    /// Material `index`'s override at `path` (made, with every material before it, when missing).
    pub fn material_mut(&mut self, path: &[u32], index: usize) -> &mut MaterialDrawOverride {
        let materials = if path.is_empty() { &mut self.materials } else { &mut self.node_mut(path).materials };
        if materials.len() <= index {
            materials.resize(index + 1, MaterialDrawOverride::default());
        }
        &mut materials[index]
    }

    /// `GetMaterial(index)->SetColor(color)`.
    pub fn set_material_color(&mut self, path: &[u32], index: usize, color: [f32; 3]) {
        self.material_mut(path, index).diffuse = Some(color);
    }

    /// `GetMaterial(index)->SetOpacity(opacity)`.
    pub fn set_material_opacity(&mut self, path: &[u32], index: usize, opacity: f32) {
        self.material_mut(path, index).opacity = Some(opacity);
    }

    /// `GetMaterial(index)->SetTexture(texture)` (None: untextured).
    pub fn set_material_texture(&mut self, path: &[u32], index: usize, texture: Option<MaterialTexture>) {
        self.material_mut(path, index).texture = Some(texture);
    }

    /// Frame 0's internal transform of the sub-model at `path` (not empty) replaced (`Some`) or given back (`None`).
    pub fn set_internal_frame0(&mut self, path: &[u32], t: Option<[[f32; 4]; 4]>) {
        if t.is_none() && self.node(path).is_none() {
            return;
        }
        self.node_mut(path).internal_frame0 = t;
    }

    /// The vertex edit of the node at `path` (`[]`: the root), when it has one.
    pub fn vertex_edit(&self, path: &[u32]) -> Option<&VertexEdit> {
        self.vertex_edits.iter().find(|e| e.path == path)
    }

    /// `f` on the vertex edit at `path` (made when missing); an edit left showing and saving nothing is dropped, so
    /// a node given back its loaded vertices draws as one never edited.
    fn edit_vertices<R>(&mut self, path: &[u32], f: impl FnOnce(&mut VertexEdit) -> R) -> R {
        let at = match self.vertex_edits.iter().position(|e| e.path == path) {
            Some(at) => at,
            None => {
                self.vertex_edits.push(VertexEdit { path: path.to_vec(), ..VertexEdit::default() });
                self.vertex_edits.len() - 1
            }
        };
        let result = f(&mut self.vertex_edits[at]);
        let e = &self.vertex_edits[at];
        if e.shown.is_empty() && e.saved.is_none() {
            self.vertex_edits.swap_remove(at);
        }
        result
    }

    /// The node's frame-0 texture coordinates set to `uvs`, nothing saved (`EENuclear`'s scroll, which stays).
    pub fn set_vertex_uvs(&mut self, path: &[u32], uvs: Vec<[f32; 2]>) {
        self.edit_vertices(path, |e| e.shown.uvs = Some(uvs));
    }

    /// The node's frame-0 points (when given) and texture coordinates set, what they replaced saved for
    /// [`Self::pop_vertex_edit`] (a scroll or the beam's stretch, given back after the draw).
    pub fn push_vertex_edit(&mut self, path: &[u32], points: Option<Vec<[f32; 3]>>, uvs: Vec<[f32; 2]>) {
        self.edit_vertices(path, |e| {
            e.saved = Some(e.shown.clone());
            if points.is_some() {
                e.shown.points = points;
            }
            e.shown.uvs = Some(uvs);
        });
    }

    /// The vertices a [`Self::push_vertex_edit`] replaced given back (nothing without one).
    pub fn pop_vertex_edit(&mut self, path: &[u32]) {
        if self.vertex_edit(path).is_none() {
            return;
        }
        self.edit_vertices(path, |e| {
            if let Some(saved) = e.saved.take() {
                e.shown = saved;
            }
        });
    }
}

/// Renderer-owned store of [`LoadedModel`] hierarchies, keyed by generational [`ModelId`].
#[derive(Default)]
pub struct ModelStore {
    models: Table<LoadedModel>,
    /// Per-slot metadata `(live_id, is_dynamic)` indexed by `ModelId::index()`.
    /// Static (`false`) entries come from glTF/CEM load; dynamic (`true`) entries are procedural models whose geometry
    /// may change between draws (e.g. selection rings, farms). Keeping the live `ModelId` lets
    /// [`Self::clear_dynamic`] remove dynamic slots via [`Table::remove`] so generations advance and stale ids never
    /// alias new models.
    slots: Vec<Option<(ModelId, bool)>>,
}

impl ModelStore {
    fn set_slot(&mut self, id: ModelId, dynamic: bool) {
        let idx = id.index() as usize;
        if idx >= self.slots.len() {
            self.slots.resize(idx + 1, None);
        }
        self.slots[idx] = Some((id, dynamic));
    }

    /// Inserts a static (glTF/CEM-loaded) [`LoadedModel`] and returns its generational [`ModelId`].
    pub fn insert(&mut self, model: LoadedModel) -> ModelId {
        let id = self.models.insert(model);
        self.set_slot(id, false);
        id
    }

    /// Inserts a dynamic/procedural [`LoadedModel`] and returns its generational [`ModelId`].
    pub fn insert_dynamic(&mut self, model: LoadedModel) -> ModelId {
        let id = self.models.insert(model);
        self.set_slot(id, true);
        id
    }

    /// Replaces an existing dynamic [`ModelId`] in place if still live and dynamic; otherwise inserts a new dynamic
    /// entry. Never overwrites a static slot or flips it to dynamic.
    pub fn update_dynamic(&mut self, existing: Option<ModelId>, model: LoadedModel) -> ModelId {
        if let Some(id) = existing {
            if self.is_dynamic(id) {
                if let Some(slot) = self.models.get_mut(id) {
                    *slot = model;
                    return id;
                }
            }
        }
        self.insert_dynamic(model)
    }

    /// Returns `true` when `id` is live and registered as a static (glTF/CEM) model.
    pub fn is_static(&self, id: ModelId) -> bool {
        self.models.get(id).is_some()
            && matches!(self.slots.get(id.index() as usize), Some(Some((slot_id, false))) if *slot_id == id)
    }

    /// Returns `true` when `id` is live and registered as a dynamic/procedural model.
    pub fn is_dynamic(&self, id: ModelId) -> bool {
        self.models.get(id).is_some()
            && matches!(self.slots.get(id.index() as usize), Some(Some((slot_id, true))) if *slot_id == id)
    }

    /// Returns `true` when `id` is live and its node hierarchy (in breadth-first order) has the exact same
    /// [`MeshKey`] sequence as `keys`. Used by procedural/effect draws to reuse cached [`LoadedModel`]s without
    /// rebuilding or re-extracting vertex data when geometry has not changed.
    pub fn matches_keys(&self, id: ModelId, keys: &[MeshKey]) -> bool {
        let Some(loaded) = self.models.get(id) else {
            return false;
        };
        let mut queue = VecDeque::new();
        queue.push_back(&loaded.root);
        let mut idx = 0;
        while let Some(node) = queue.pop_front() {
            if keys.get(idx) != Some(&node.key) {
                return false;
            }
            idx += 1;
            for sub in &node.sub_models {
                queue.push_back(sub);
            }
        }
        idx == keys.len()
    }

    /// Borrows a [`LoadedModel`] by its typed [`ModelId`].
    pub fn get(&self, id: ModelId) -> Option<&LoadedModel> {
        self.models.get(id)
    }

    /// Mutably borrows a [`LoadedModel`] by its typed [`ModelId`].
    pub fn get_mut(&mut self, id: ModelId) -> Option<&mut LoadedModel> {
        self.models.get_mut(id)
    }

    /// Removes a [`LoadedModel`] by its typed [`ModelId`].
    pub fn remove(&mut self, id: ModelId) -> Option<LoadedModel> {
        let removed = self.models.remove(id)?;
        if let Some(slot) = self.slots.get_mut(id.index() as usize) {
            *slot = None;
        }
        Some(removed)
    }

    pub fn len(&self) -> usize {
        self.models.len()
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }

    /// Clears only dynamic/procedural models (e.g. on map teardown), advancing their slot generations while retaining
    /// persistent static (glTF/CEM) models across games in the same session.
    pub fn clear_dynamic(&mut self) {
        for entry in &mut self.slots {
            if let Some((id, true)) = *entry {
                *entry = None;
                self.models.remove(id);
            }
        }
    }

    /// Collects every [`MeshId`] referenced by any live static (glTF/CEM) [`LoadedModel`] in this store.
    pub fn static_mesh_ids(&self) -> HashSet<MeshId> {
        fn collect(node: &LoadedNode, out: &mut HashSet<MeshId>) {
            out.insert(node.mesh);
            for sub in &node.sub_models {
                collect(sub, out);
            }
        }
        let mut out = HashSet::new();
        for entry in &self.slots {
            if let Some((id, false)) = *entry {
                if let Some(loaded) = self.models.get(id) {
                    collect(&loaded.root, &mut out);
                }
            }
        }
        out
    }

    /// Walks `model` directly from this store, emitting [`ModelPiece`]s into `dest` using preloaded [`MeshId`]s
    /// (returns the number of pieces emitted, or `None` if `model` is not in the store).
    #[allow(clippy::too_many_arguments)]
    pub fn record_model(
        &self,
        model: ModelId,
        draw: &ModelDrawState,
        view: &ModelView,
        detail: f32,
        state: ModelState,
        meshes: &MeshTable,
        textures: &AnimatedTextures,
        dest: &mut ModelDraws,
    ) -> Option<usize> {
        let loaded = self.models.get(model)?;
        let before = dest.pieces.len();
        let mut state_slot: Option<u32> = None;
        let mut path = Vec::new();
        let walk = Walk { draw, view, detail, state: &state, meshes, textures };
        walk_node(&loaded.root, &walk, &mut path, None, &mut state_slot, dest);
        Some(dest.pieces.len() - before)
    }
}

/// What a node passes down to its sub-models: its world transform and scale, and the opacity, frames and fraction
/// they take unless they have their own.
#[derive(Clone, Copy)]
struct Inherited<'a> {
    transform: &'a [[f32; 4]; 4],
    scale: f32,
    opacity: f32,
    current_frame: u32,
    next_frame: u32,
    fraction: f32,
}

/// What a whole model's walk draws with.
struct Walk<'a> {
    draw: &'a ModelDrawState,
    view: &'a ModelView,
    detail: f32,
    state: &'a ModelState,
    meshes: &'a MeshTable,
    textures: &'a AnimatedTextures,
}

fn walk_node(
    node: &LoadedNode,
    walk: &Walk<'_>,
    path: &mut Vec<u32>,
    parent: Option<Inherited<'_>>,
    state_slot: &mut Option<u32>,
    dest: &mut ModelDraws,
) {
    let Walk { draw, view, detail, state, meshes, textures } = *walk;
    let (local, node_scale, node_opacity, current_frame, next_frame, raw_fraction, mat_overrides) = match parent {
        None => {
            let cf = draw.current_frame;
            let local = draw.root_transform.unwrap_or_else(|| {
                compose_graphics_transform(
                    &node.internal_transform(cf),
                    draw.pre_transform.as_ref(),
                    draw.world_transform.as_ref(),
                    draw.scale,
                )
            });
            (local, draw.scale, draw.opacity, cf, draw.next_frame, draw.fraction, draw.materials.as_slice())
        }
        Some(up) => {
            let ov = if draw.node_overrides.is_empty() {
                None
            } else {
                draw.node_overrides.iter().find(|o| o.path.as_slice() == path.as_slice())
            };
            let cf = ov.and_then(|o| o.current_frame).unwrap_or(up.current_frame);
            let nf = ov.and_then(|o| o.next_frame).unwrap_or(up.next_frame);
            let frac = ov.and_then(|o| o.fraction).unwrap_or(up.fraction);
            let op = ov.and_then(|o| o.opacity).unwrap_or(up.opacity);
            let sc = ov.and_then(|o| o.scale).unwrap_or(1.0);
            let local = ov.and_then(|o| o.transform).unwrap_or_else(|| {
                let internal = match ov.and_then(|o| o.internal_frame0) {
                    Some(t) if cf == 0 => t,
                    _ => node.internal_transform(cf),
                };
                compose_graphics_transform(
                    &internal,
                    ov.and_then(|o| o.pre_transform.as_ref()),
                    ov.and_then(|o| o.post_transform.as_ref()),
                    sc,
                )
            });
            let mats = ov.map(|o| o.materials.as_slice()).unwrap_or(&[]);
            (local, sc, op, cf, nf, frac, mats)
        }
    };
    let (transform, scale) = match parent {
        None => (local, node_scale),
        Some(up) => (multiply(up.transform, &local), node_scale * up.scale),
    };
    if view.node_visible(node, current_frame, scale, &transform) {
        let lod = if parent.is_none() {
            let size = view.pixel_size(node, &transform, scale);
            level_of_detail(size, view.view_width, detail, node.lods.len() as u32)
        } else {
            0
        };
        if let Some(entry) = meshes.get(node.mesh) {
            if let Some(lod_range) = entry.lods.get(lod as usize) {
                let frame = current_frame.min(entry.frame_count.saturating_sub(1));
                let (tween_next, fraction) = if raw_fraction != 0.0 {
                    (next_frame.min(entry.frame_count.saturating_sub(1)), raw_fraction)
                } else {
                    (frame, 0.0)
                };
                for (i, mat) in node.materials.iter().enumerate() {
                    let (polygon_start, polygon_length) = mat.lod_range(lod);
                    if polygon_length == 0 {
                        continue;
                    }
                    let first = lod_range.start + polygon_start * 3;
                    let end = first + polygon_length * 3;
                    if end > lod_range.end {
                        continue;
                    }
                    let ov = mat_overrides.get(i);
                    // the material's texture at the frame it shows now, sampled with its stage
                    let (texture, stage) = ov
                        .and_then(|o| o.texture)
                        .unwrap_or(mat.texture)
                        .and_then(|t| textures.resolve(t))
                        .unwrap_or((None, TextureStage::default()));
                    let TextureStage { mip_map_bias, address_mode, color_mode, alpha_mode } = stage;
                    let color = ov.and_then(|o| o.diffuse).unwrap_or(mat.diffuse);
                    let mat_opacity = ov.and_then(|o| o.opacity).unwrap_or(mat.opacity);
                    let specular = ov.and_then(|o| o.specular).unwrap_or(mat.specular);
                    let specular_power = ov.and_then(|o| o.specular_power).unwrap_or(mat.specular_power);
                    let state_idx = *state_slot.get_or_insert_with(|| dest.state(state.clone()));
                    dest.pieces.push(ModelPiece {
                        mesh: node.mesh,
                        indices: first..end,
                        vertex_start: mat.vertex_start,
                        frame,
                        next_frame: tween_next,
                        fraction,
                        world: transform,
                        texture,
                        diffuse: [color[0], color[1], color[2], mat_opacity * node_opacity],
                        ambient: color,
                        specular,
                        specular_power,
                        state: state_idx,
                        mip_map_bias: if texture.is_some() { mip_map_bias.clamp(-16.0, 15.99) } else { 0.0 },
                        address_mode,
                        color_mode: if texture.is_some() { color_mode } else { StageOp::Diffuse },
                        alpha_mode: if texture.is_some() { alpha_mode } else { StageOp::Diffuse },
                    });
                }
            }
        }
    }
    for (j, sub) in node.sub_models.iter().enumerate() {
        if !draw.node_overrides.is_empty() {
            path.push(j as u32);
        }
        let down = Inherited {
            transform: &transform,
            scale,
            opacity: node_opacity,
            current_frame,
            next_frame,
            fraction: raw_fraction,
        };
        walk_node(sub, walk, path, Some(down), state_slot, dest);
        if !draw.node_overrides.is_empty() {
            path.pop();
        }
    }
}
