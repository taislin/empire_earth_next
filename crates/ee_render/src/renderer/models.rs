//! The models pass's description (R3.4): what the classic `DrawModelHierarchy` drew for the units' scene (units,
//! buildings, trees and the other map objects), as data built on the CPU.
//!
//! - **Meshes live on the GPU** ([`MeshTable`]): a model's every frame of vertices and its levels of detail's
//!   indices, uploaded once when the model is first drawn, found again by a [`MeshKey`] (the model's name, its place
//!   under its root, its counts: never an address).
//! - **A piece** ([`ModelPiece`]) is one material of one model of the hierarchy as the classic drew it: its mesh, its
//!   level of detail's index range, the frames it blends (the classic's `CopyAndSmooth*`, now on the GPU), its
//!   world transform, texture, material colour and opacity, and the scene's state it was drawn in.
//! - **The state** ([`ModelState`]) is the few things the units' scene changes between models: the lighting (off, or
//!   the ambient and the directional lights), the colour's source (material or vertex), the fog, the blending, the
//!   depth test, write and range, the alpha test, the culling. No render-state array: each is a typed field.
//!
//! The hierarchy walk ([`model_pieces`]) is the classic's: the transforms composed down the hierarchy, the root's
//! level of detail from its size on the screen, a model not visible skipped (its sub-models still walked), a
//! material without polygons skipped.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::ids::{Id, Table};
use super::terrain::{multiply, DirectionalLight, Fog};
use super::textures::TextureId;

/// One vertex of a model's frame: position, normal, colour (a D3D `ARGB` dword: white for the uncoloured models),
/// texture coordinate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModelVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: u32,
    pub uv: [f32; 2],
}

/// A vertex's bytes on the GPU (36: position, normal, colour, texture coordinate).
pub const VERTEX_BYTES: u64 = 36;

impl ModelVertex {
    pub fn gpu(&self) -> [u32; 9] {
        let f = f32::to_bits;
        let [x, y, z] = self.position;
        let [nx, ny, nz] = self.normal;
        [f(x), f(y), f(z), f(nx), f(ny), f(nz), self.color, f(self.uv[0]), f(self.uv[1])]
    }
}

/// A mesh's data: every frame's vertices, frame after frame (`vertex_count` each), and every level of detail's
/// triangle indices (relative to a material's first vertex, as the classic arrays hold them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub vertex_count: u32,
    pub frame_count: u32,
    pub vertices: Vec<ModelVertex>,
    pub indices: Vec<u16>,
    /// each level of detail's indices in `indices`
    pub lods: Vec<Range<u32>>,
}

/// What finds a mesh again: the model's name, the sub-model indices from its root, its vertex, frame and polygon
/// counts, and a hash of its geometry (frame-0 vertices and LOD-0 indices). Many models (for instance the maple and
/// spruce tree variants) share `"Scene Root"` and identical counts, and dynamic meshes such as selection rings mutate
/// vertex colours per unit; the content hash distinguishes them without ever using an address.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct MeshKey {
    pub name: Vec<u8>,
    pub path: Vec<u32>,
    pub vertices: u32,
    pub frames: u32,
    pub polygons: u32,
    pub content_hash: u64,
}

/// FNV-1a 64-bit hash over a mesh's identifying geometry (frame-0 vertices, LOD-0 indices, and metadata) so distinct
/// models with identical node names and counts never collide in [`MeshTable`].
pub struct MeshHasher(u64);

impl Default for MeshHasher {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl MeshHasher {
    #[inline]
    pub fn write_u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    #[inline]
    pub fn write_f32(&mut self, v: f32) {
        self.write_u32(v.to_bits());
    }

    #[inline]
    pub fn write_u16(&mut self, v: u16) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    #[inline]
    pub fn finish(&self) -> u64 {
        self.0
    }
}

/// A mesh of the table: its key, its data until the pass uploads it.
#[derive(Debug)]
pub struct MeshEntry {
    pub key: MeshKey,
    pub data: Option<MeshData>,
    /// each level of detail's indices (kept after the upload: the pieces' ranges)
    pub lods: Vec<Range<u32>>,
    pub vertex_count: u32,
    pub frame_count: u32,
}

pub type MeshId = Id<MeshEntry>;

/// The renderer's meshes, by key.
#[derive(Default)]
pub struct MeshTable {
    table: Table<MeshEntry>,
    by_key: HashMap<MeshKey, MeshId>,
}

impl MeshTable {
    /// The mesh of `key`, its data read by `load` the first time only.
    pub fn id(&mut self, key: MeshKey, load: impl FnOnce() -> MeshData) -> MeshId {
        if let Some(&id) = self.by_key.get(&key) {
            return id;
        }
        let data = load();
        let entry = MeshEntry {
            key: key.clone(),
            lods: data.lods.clone(),
            vertex_count: data.vertex_count,
            frame_count: data.frame_count,
            data: Some(data),
        };
        let id = self.table.insert(entry);
        self.by_key.insert(key, id);
        id
    }

    pub fn get(&self, id: MeshId) -> Option<&MeshEntry> {
        self.table.get(id)
    }

    /// Whether a mesh with `key` is already loaded in this table.
    pub fn contains_key(&self, key: &MeshKey) -> bool {
        self.by_key.contains_key(key)
    }

    /// The data of a mesh not yet uploaded (the pass takes it once).
    pub fn take_data(&mut self, id: MeshId) -> Option<MeshData> {
        self.table.get_mut(id).and_then(|e| e.data.take())
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }

    /// Drops every cached mesh (e.g. on full renderer reset).
    pub fn clear(&mut self) {
        self.table = Table::default();
        self.by_key.clear();
    }

    /// Retains only cached meshes whose [`MeshId`] is in `keep`, removing dynamic/procedural meshes while keeping
    /// persistent static meshes intact across games.
    pub fn retain_static(&mut self, keep: &HashSet<MeshId>) {
        let mut drop_ids = Vec::new();
        self.by_key.retain(|_, &mut id| {
            if keep.contains(&id) {
                true
            } else {
                drop_ids.push(id);
                false
            }
        });
        for id in drop_ids {
            self.table.remove(id);
        }
    }
}

/// How a piece's colour and the frame's colour combine (the D3D blend factors the units' scene uses).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Blend {
    /// source alpha, one minus source alpha
    #[default]
    Alpha,
    /// one, one (the translucent units on a card that cannot modulate alpha)
    Add,
    /// any other pair, as the GE blend values (source, destination)
    Other(u32, u32),
}

/// A depth or alpha comparison (GE's `kCompare*`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Compare {
    Never,
    Less,
    #[default]
    LessEqual,
    Equal,
    NotEqual,
    GreaterEqual,
    Greater,
    Always,
}

impl Compare {
    /// From GE's `kCompare*` (an unknown value: always).
    pub fn from_ge(value: u32) -> Compare {
        match value {
            0 => Compare::Never,
            1 => Compare::Less,
            2 => Compare::LessEqual,
            3 => Compare::Equal,
            4 => Compare::NotEqual,
            5 => Compare::GreaterEqual,
            6 => Compare::Greater,
            _ => Compare::Always,
        }
    }

    /// The WGSL test's code (the shader's `passes`).
    pub fn code(self) -> u32 {
        match self {
            Compare::Never => 1,
            Compare::Less => 2,
            Compare::Equal => 3,
            Compare::LessEqual => 4,
            Compare::Greater => 5,
            Compare::NotEqual => 6,
            Compare::GreaterEqual => 7,
            Compare::Always => 8,
        }
    }
}

/// The depth: tested by `test` (None: no test), written or not, over the viewport's depth range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Depth {
    pub test: Option<Compare>,
    pub write: bool,
    pub range: (f32, f32),
}

impl Default for Depth {
    fn default() -> Self {
        Depth { test: Some(Compare::LessEqual), write: true, range: (0.0, 1.0) }
    }
}

impl Depth {
    /// From GE's z buffer mode (bit 0: write; either bit: test), its compare and the viewport's depth range.
    pub fn from_ge(mode: u32, compare: u32, range: (f32, f32)) -> Depth {
        let write = mode & 1 != 0;
        let test = (mode & 2 != 0 || write).then(|| Compare::from_ge(compare));
        Depth { test, write, range }
    }
}

/// One directional light of the models pass: its diffuse colour, specular colour, and direction towards it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModelLight {
    pub diffuse: [f32; 3],
    pub specular: [f32; 3],
    pub to_light: [f32; 3],
}

impl From<DirectionalLight> for ModelLight {
    fn from(l: DirectionalLight) -> Self {
        ModelLight { diffuse: l.diffuse, specular: [0.0; 3], to_light: l.to_light }
    }
}

/// The scene's lighting of a piece: the device's ambient (as its bytes) and its directional lights.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lighting {
    pub ambient: [f32; 3],
    pub lights: Vec<ModelLight>,
}

/// How a texture stage combines texture and diffuse colour or alpha (`GETStage` `kStageOp*`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StageOp {
    /// texture * diffuse (`kStageOpModulate` / `kStageOpModulateCurrent`)
    #[default]
    Modulate,
    /// diffuse only (`kStageOpDiffuse`)
    Diffuse,
    /// texture only (`kStageOpTexture`)
    Texture,
}

impl StageOp {
    pub fn from_ge(mode: u32) -> StageOp {
        match mode {
            0 => StageOp::Diffuse,
            1 => StageOp::Texture,
            _ => StageOp::Modulate,
        }
    }

    pub fn bits(self) -> u32 {
        match self {
            StageOp::Modulate => 0,
            StageOp::Diffuse => 1,
            StageOp::Texture => 2,
        }
    }
}

/// Texture coordinate addressing mode (`GETStage` `kAddressing*`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AddressMode {
    #[default]
    Wrap,
    Clamp,
    Mirror,
}

impl AddressMode {
    pub fn from_ge(mode: u32) -> AddressMode {
        match mode {
            0 => AddressMode::Clamp,
            1 => AddressMode::Mirror,
            _ => AddressMode::Wrap,
        }
    }
}

/// The state the units' scene draws a piece in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelState {
    /// None: unlit (the vertex colour, the material ignored, as Direct3D 7 without lighting)
    pub lighting: Option<Lighting>,
    /// the material's colours from the vertices (GE's shading colour source 1) instead of the material
    pub vertex_color: bool,
    pub fog: Option<Fog>,
    pub blend: Blend,
    pub depth: Depth,
    /// the alpha test: its comparison and reference (0..255)
    pub alpha_test: Option<(Compare, f32)>,
    /// GE's culling: 0 none, 1 clockwise (the back faces of the classic winding), 2 counter-clockwise
    pub culling: u32,
    /// GE's colour keying (`SetColorKeying`): discard texels with `t.a == 0.0`
    pub color_key: bool,
    /// GE's specular enable (`SetSpecular` / `GXRS_SPECULARENABLE`): additive Blinn-Phong specular highlight
    pub specular: bool,
}

/// One material of one model as drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelPiece {
    pub mesh: MeshId,
    /// the level of detail's triangles of the material: indices into the mesh's index list
    pub indices: Range<u32>,
    /// the material's first vertex in a frame
    pub vertex_start: u32,
    /// the frame drawn and the next one it blends towards by `fraction` (0: the frame alone)
    pub frame: u32,
    pub next_frame: u32,
    pub fraction: f32,
    /// model to world (rows, column vectors)
    pub world: [[f32; 4]; 4],
    pub texture: Option<TextureId>,
    /// the material's colour and opacity (times the model's), its ambient colour, and its specular colour + power
    pub diffuse: [f32; 4],
    pub ambient: [f32; 3],
    pub specular: [f32; 3],
    pub specular_power: f32,
    /// the piece's state: an index into [`ModelDraws::states`]
    pub state: u32,
    /// the texture stage's MIP-map LOD bias (clamped to -16..15.99, matching GX)
    pub mip_map_bias: f32,
    /// the texture stage's addressing mode
    pub address_mode: AddressMode,
    /// the texture stage's colour and alpha combiner operations
    pub color_mode: StageOp,
    pub alpha_mode: StageOp,
}

/// The models drawn since the last flush, in the classic's order, with the camera they are seen by.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelDraws {
    pub pieces: Vec<ModelPiece>,
    pub states: Vec<ModelState>,
    pub camera_inverse: [[f32; 4]; 4],
    pub camera_to_clip: [[f32; 4]; 4],
    /// the view rectangle in pixels
    pub viewport: [u32; 4],
}

impl ModelDraws {
    /// The index of `state` in the list (added when it differs from the last one).
    pub fn state(&mut self, state: ModelState) -> u32 {
        if self.states.last() != Some(&state) {
            self.states.push(state);
        }
        (self.states.len() - 1) as u32
    }
}

/// A model of the hierarchy as the walk reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ModelFacts {
    pub material_count: u32,
    pub lod_count: u32,
    pub sub_model_count: u32,
    pub current_frame: u32,
    pub next_frame: u32,
    pub frame_count: u32,
    pub scale: f32,
    pub opacity: f32,
    pub fraction: f32,
    /// the graphics transform (rows, column vectors)
    pub transform: [[f32; 4]; 4],
}

/// A material of one level of detail as the walk reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MaterialFacts<T> {
    pub texture: T,
    pub polygon_start: u32,
    pub polygon_length: u32,
    pub vertex_start: u32,
    pub opacity: f32,
    pub color: [f32; 3],
    pub specular: [f32; 3],
    pub specular_power: f32,
    pub mip_map_bias: f32,
    pub address_mode: AddressMode,
    pub color_mode: StageOp,
    pub alpha_mode: StageOp,
}

/// The models' reads (the GE models in the game, a fake in tests). `M` a model, `T` a texture of the source.
pub trait ModelSource {
    type Model: Copy;
    type Texture: Copy;
    fn facts(&mut self, model: Self::Model) -> ModelFacts;
    /// whether the model at `transform` and `scale` is in the view (the classic's visibility test)
    fn visible(&mut self, model: Self::Model, scale: f32, transform: &[[f32; 4]; 4]) -> bool;
    /// the model's size on the screen (`GetPixelSize`)
    fn pixel_size(&mut self, model: Self::Model, transform: &[[f32; 4]; 4], scale: f32) -> f32;
    /// the view rectangle's width
    fn view_width(&mut self) -> f32;
    fn material(&mut self, model: Self::Model, index: u32, lod: u32) -> MaterialFacts<Self::Texture>;
    fn sub_model(&mut self, model: Self::Model, index: u32) -> Self::Model;
}

/// A piece the walk found, on the source's model and texture (resolved to the renderer's mesh and texture later).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkedPiece<M, T> {
    pub model: M,
    /// the sub-model indices from the root
    pub depth: u32,
    pub lod: u32,
    pub material: MaterialFacts<T>,
    pub facts: ModelFacts,
    pub world: [[f32; 4]; 4],
}

/// `lrintf`: the nearest integer, ties to even (the classic's `float_to_long`).
fn round_even(v: f32) -> i64 {
    v.round_ties_even() as i64
}

/// The root's level of detail from its size on the screen: `(1 - min(1, size x 800 / width / detail)) x count`,
/// rounded, at most the last.
pub fn level_of_detail(pixel_size: f32, view_width: f32, detail: f32, lod_count: u32) -> u32 {
    let mut pixel_detail = pixel_size * (800.0 / view_width) / detail;
    if 1.0 < pixel_detail {
        pixel_detail = 1.0;
    }
    let lod = round_even((1.0 - pixel_detail) * lod_count as f32) as u32;
    let last = lod_count.wrapping_sub(1);
    if lod >= last {
        last
    } else {
        lod
    }
}

/// A walked piece with its path: the sub-model indices from the root.
pub type PathedPiece<M, T> = (Vec<u32>, WalkedPiece<M, T>);

/// `DrawModelHierarchy`'s walk from `model`: every visible model's materials with polygons, in the classic's order
/// (a model's materials, then its sub-models, depth first), with `path` the sub-model indices from the root.
pub fn model_pieces<S: ModelSource>(
    source: &mut S,
    model: S::Model,
    detail: f32,
) -> Vec<PathedPiece<S::Model, S::Texture>> {
    let mut out = Vec::new();
    walk(source, model, detail, None, &mut Vec::new(), &mut out);
    out
}

type Walked<S> = (Vec<u32>, WalkedPiece<<S as ModelSource>::Model, <S as ModelSource>::Texture>);

fn walk<S: ModelSource>(
    source: &mut S,
    model: S::Model,
    detail: f32,
    parent: Option<(&[[f32; 4]; 4], f32)>,
    path: &mut Vec<u32>,
    out: &mut Vec<Walked<S>>,
) {
    let facts = source.facts(model);
    let (transform, scale) = match parent {
        None => (facts.transform, facts.scale),
        Some((p, parent_scale)) => (multiply(p, &facts.transform), facts.scale * parent_scale),
    };
    if source.visible(model, scale, &transform) {
        let lod = if parent.is_none() {
            let width = source.view_width();
            let size = source.pixel_size(model, &transform, scale);
            level_of_detail(size, width, detail, facts.lod_count)
        } else {
            0
        };
        for i in 0..facts.material_count {
            let material = source.material(model, i, lod);
            if material.polygon_length == 0 {
                continue;
            }
            let piece = WalkedPiece { model, depth: path.len() as u32, lod, material, facts, world: transform };
            out.push((path.clone(), piece));
        }
    }
    for j in 0..facts.sub_model_count {
        let sub = source.sub_model(model, j);
        path.push(j);
        walk(source, sub, detail, Some((&transform, scale)), path, out);
        path.pop();
    }
}

/// A walked piece on the renderer's mesh and texture: its index range in the mesh's level of detail (None when the
/// level or the range is not in the mesh), its frames, colours and state.
pub fn piece<M, T>(
    walked: &WalkedPiece<M, T>,
    mesh: MeshId,
    entry: &MeshEntry,
    texture: Option<TextureId>,
    state: u32,
) -> Option<ModelPiece> {
    let lod = entry.lods.get(walked.lod as usize)?;
    let m = &walked.material;
    let first = lod.start + m.polygon_start * 3;
    let end = first + m.polygon_length * 3;
    if end > lod.end {
        return None;
    }
    let f = &walked.facts;
    let frame = f.current_frame.min(entry.frame_count.saturating_sub(1));
    let (next_frame, fraction) = if f.fraction != 0.0 {
        (f.next_frame.min(entry.frame_count.saturating_sub(1)), f.fraction)
    } else {
        (frame, 0.0)
    };
    Some(ModelPiece {
        mesh,
        indices: first..end,
        vertex_start: m.vertex_start,
        frame,
        next_frame,
        fraction,
        world: walked.world,
        texture,
        diffuse: [m.color[0], m.color[1], m.color[2], m.opacity * f.opacity],
        ambient: m.color,
        specular: m.specular,
        specular_power: m.specular_power,
        state,
        mip_map_bias: if texture.is_some() { m.mip_map_bias.clamp(-16.0, 15.99) } else { 0.0 },
        address_mode: m.address_mode,
        color_mode: if texture.is_some() { m.color_mode } else { StageOp::Diffuse },
        alpha_mode: if texture.is_some() { m.alpha_mode } else { StageOp::Diffuse },
    })
}

/// A piece's words for the GPU's piece list: the world transform by columns, the diffuse colour, the ambient colour,
/// the specular colour + power, then (fraction, state, mip_map_bias, stage_flags): 32 words.
pub fn piece_words(p: &ModelPiece) -> [u32; 32] {
    let mut out = [0u32; 32];
    for column in 0..4 {
        for row in 0..4 {
            out[column * 4 + row] = p.world[row][column].to_bits();
        }
    }
    for (i, v) in p.diffuse.iter().enumerate() {
        out[16 + i] = v.to_bits();
    }
    for (i, v) in p.ambient.iter().enumerate() {
        out[20 + i] = v.to_bits();
    }
    for (i, v) in p.specular.iter().enumerate() {
        out[24 + i] = v.to_bits();
    }
    out[27] = p.specular_power.to_bits();
    out[28] = p.fraction.to_bits();
    out[29] = p.state;
    out[30] = p.mip_map_bias.to_bits();
    out[31] = p.color_mode.bits() | (p.alpha_mode.bits() << 2) | (u32::from(p.texture.is_some()) << 4);
    out
}

/// The lights a state's words hold at most (Direct3D 7's eight).
pub const MAX_LIGHTS: usize = 8;

/// A state's words for the GPU's state list: the ambient (rgb, lit), the fog (start, end, on), its colour, the modes
/// (vertex colour | color_key<<1 | specular<<2, light count, alpha test code, alpha reference), then eight lights
/// (diffuse, specular, direction towards it): 16 + 8 x 12 = 112 words.
pub fn state_words(s: &ModelState) -> [u32; 112] {
    let mut out = [0u32; 112];
    let f = f32::to_bits;
    if let Some(l) = &s.lighting {
        out[0..3].copy_from_slice(&l.ambient.map(f));
        out[3] = f(1.0);
        out[13] = l.lights.len().min(MAX_LIGHTS) as u32;
        for (i, light) in l.lights.iter().take(MAX_LIGHTS).enumerate() {
            let base = 16 + i * 12;
            out[base..base + 3].copy_from_slice(&light.diffuse.map(f));
            out[base + 4..base + 7].copy_from_slice(&light.specular.map(f));
            out[base + 8..base + 11].copy_from_slice(&light.to_light.map(f));
        }
    }
    if let Some(fog) = s.fog {
        out[4] = f(fog.start);
        out[5] = f(fog.end);
        out[6] = f(1.0);
        out[8..11].copy_from_slice(&fog.color.map(|c| f(f32::from(c) / 255.0)));
    }
    let spec_enabled = s.specular && s.lighting.is_some();
    out[12] = u32::from(s.vertex_color) | (u32::from(s.color_key) << 1) | (u32::from(spec_enabled) << 2);
    if let Some((compare, reference)) = s.alpha_test {
        out[14] = compare.code();
        out[15] = f(reference);
    }
    out
}

/// The frame's uniforms: the camera's inverse and camera to clip by columns, the half pixel: 36 floats.
pub fn frame_uniforms(d: &ModelDraws) -> [f32; 36] {
    let mut out = [0.0f32; 36];
    for column in 0..4 {
        for row in 0..4 {
            out[column * 4 + row] = d.camera_inverse[row][column];
            out[16 + column * 4 + row] = d.camera_to_clip[row][column];
        }
    }
    let [_, _, w, h] = d.viewport;
    out[32] = if w != 0 { 1.0 / w as f32 } else { 0.0 };
    out[33] = if h != 0 { 1.0 / h as f32 } else { 0.0 };
    out
}

/// Runs of pieces drawn as one instanced draw: consecutive pieces of one mesh, index range, frames, texture and
/// pipeline (blend, depth, culling); each run the range of pieces it draws.
pub fn instance_runs(d: &ModelDraws) -> Vec<Range<u32>> {
    let mut runs: Vec<Range<u32>> = Vec::new();
    let key = |p: &ModelPiece| {
        let s = &d.states[p.state as usize];
        (
            p.mesh,
            p.indices.clone(),
            p.vertex_start,
            p.frame,
            p.next_frame,
            p.texture,
            p.address_mode,
            s.blend,
            s.culling,
        )
    };
    for (i, p) in d.pieces.iter().enumerate() {
        let i = i as u32;
        match runs.last_mut() {
            Some(run)
                if key(&d.pieces[run.start as usize]) == key(p)
                    && d.states[d.pieces[run.start as usize].state as usize].depth
                        == d.states[p.state as usize].depth =>
            {
                run.end = i + 1
            }
            _ => runs.push(i..i + 1),
        }
    }
    runs
}
