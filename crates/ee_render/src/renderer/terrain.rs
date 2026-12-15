//! The terrain pass's description (R3.2): what the classic `Draw(GETerrainMesh&)` drew, as data built on the CPU.
//!
//! - **The map's points live on the GPU in chunks** ([`PointCache`]): each point's height and lit colour (the
//!   classic `Light`'s arithmetic, [`TerrainLights::lit`]) in a texture of the map's points, [`CHUNK`] x [`CHUNK`]
//!   points a chunk. A chunk is uploaded when it is first seen and again only when its texels change (the editor
//!   raises or paints, the lights change), never every frame.
//! - **The fog of war is a texture** ([`WindowUpload`]): each visible point's visibility (and the water's ripple
//!   offset of an underwater point), sampled by the terrain shader at the polygon's corners. The classic shaded the
//!   fog per vertex (Gouraud): the shader reads the texture at the corner, not per pixel, so the picture is the same.
//! - **The polygons** are the visible plan's (`renderer/terrain_visible.rs`, the classic's own plan of the frame): each
//!   tile's texture layers with their corner alphas and texture coordinates, the map edge's skirts and (space maps)
//!   the cliffs, drawn material by material in the classic material map's order ([`TerrainDraw::draws`]).
//!
//! No render state here: the pass ([`super::terrain_pass`]) knows its few (alpha blending, depth LESS_EQUAL with
//! writes, no culling, the texture modulated by the corner colour, linear vertex fog).

use std::collections::HashMap;

use super::textures::TextureId;
use crate::renderer::terrain_visible::VisiblePlan;

/// A chunk's side in points.
pub const CHUNK: u32 = 64;

/// The polygons the classic arrays hold at most (`GETerrainMesh::mTerrainPolygons`): a frame past them stops there.
pub const POLYGON_CAPACITY: usize = crate::renderer::terrain_visible::TERRAIN_POLYGON_CAPACITY;

/// One directional light of the terrain: its colour and the direction towards it (the device light's negated).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DirectionalLight {
    pub diffuse: [f32; 3],
    pub to_light: [f32; 3],
}

/// The terrain's lighting as the classic `Light` gathered it: the rasterizer's computed ambient and the device's
/// directional lights in use with a colour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainLights {
    pub ambient: [f32; 3],
    pub lights: Vec<DirectionalLight>,
}

/// D3D's `D3DLIGHT_DIRECTIONAL`.
pub const LIGHT_DIRECTIONAL: u32 = 3;

impl TerrainLights {
    /// From the device's lights in use (type, diffuse, direction): only the directional ones with a colour.
    pub fn gather(ambient: [f32; 3], device: impl IntoIterator<Item = (u32, [f32; 3], [f32; 3])>) -> TerrainLights {
        let lights = device
            .into_iter()
            .filter(|&(kind, diffuse, _)| kind == LIGHT_DIRECTIONAL && diffuse != [0.0; 3])
            .map(|(_, diffuse, d)| DirectionalLight { diffuse, to_light: [-d[0], -d[1], -d[2]] })
            .collect();
        TerrainLights { ambient, lights }
    }

    /// The light a terrain point of `normal` gets: the ambient plus each light facing it, clamped to 0..1 (the
    /// classic's operand order; a NaN intensity adds nothing).
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn terrain_light(&self, normal: [f32; 3]) -> [f32; 3] {
        let mut light = self.ambient;
        for l in &self.lights {
            let d = l.to_light;
            let intensity = normal[2] * d[2] + normal[1] * d[1] + normal[0] * d[0];
            if !(intensity > 0.0) {
                continue;
            }
            for (lc, d) in light.iter_mut().zip(l.diffuse) {
                *lc += d * intensity;
            }
        }
        light.map(|c| c.clamp(0.0, 1.0))
    }

    /// The water's light: the ambient plus each light from above, clamped.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn water_light(&self) -> [f32; 3] {
        let mut light = self.ambient;
        for l in &self.lights {
            let intensity = l.to_light[2];
            if !(intensity > 0.0) {
                continue;
            }
            for (lc, d) in light.iter_mut().zip(l.diffuse) {
                *lc += d * intensity;
            }
        }
        light.map(|c| c.clamp(0.0, 1.0))
    }

    /// A terrain point's lit colour: its colour times its light.
    pub fn lit(&self, normal: [f32; 3], color: [f32; 3]) -> [f32; 3] {
        let light = self.terrain_light(normal);
        [color[0] * light[0], color[1] * light[1], color[2] * light[2]]
    }
}

/// What the terrain pass reads of one map point.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PointFacts {
    pub z: f32,
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

/// The map's points as the terrain pass reads them (the map's terrain and the mesh's colour table).
pub trait TerrainPoints {
    /// The point grid's size: columns and rows of points.
    fn size(&self) -> (u32, u32);
    /// The point at (x, y); None where the map has none.
    fn point(&self, x: u32, y: u32) -> Option<PointFacts>;
}

/// A rectangle of points: first column and row, columns and rows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl PointRect {
    /// The chunks (their column and row in chunks) any of the rectangle touches, inside a grid of `size` points.
    pub fn chunks(self, size: (u32, u32)) -> impl Iterator<Item = (u32, u32)> {
        let x1 = (self.x + self.w).min(size.0);
        let y1 = (self.y + self.h).min(size.1);
        let (cx0, cy0) = (self.x / CHUNK, self.y / CHUNK);
        let (cx1, cy1) = (x1.div_ceil(CHUNK), y1.div_ceil(CHUNK));
        let empty = self.w == 0 || self.h == 0 || self.x >= size.0 || self.y >= size.1;
        (cy0..if empty { cy0 } else { cy1 }).flat_map(move |cy| (cx0..cx1).map(move |cx| (cx, cy)))
    }
}

/// Texels for a rectangle of the points texture: (height, lit red, green, blue) per point, rows from the rectangle's
/// first.
#[derive(Clone, Debug, PartialEq)]
pub struct ChunkUpload {
    pub rect: PointRect,
    pub texels: Vec<[f32; 4]>,
}

/// The points' texels as last uploaded, by chunk: the CPU side of the points texture. It decides which chunks a
/// frame uploads (new or changed ones) without a device.
#[derive(Default)]
pub struct PointCache {
    size: (u32, u32),
    chunks: HashMap<(u32, u32), Vec<[f32; 4]>>,
}

impl PointCache {
    /// The grid's size the cache holds.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Forgets every chunk (the points texture was made again).
    pub fn clear(&mut self) {
        self.chunks.clear();
    }

    /// The chunks under `view` whose texels are new or changed, as uploads (the cache keeps them). A new grid size
    /// (another map) starts over.
    pub fn refresh(
        &mut self,
        points: &impl TerrainPoints,
        lights: &TerrainLights,
        view: PointRect,
    ) -> Vec<ChunkUpload> {
        let size = points.size();
        if size != self.size {
            self.size = size;
            self.chunks.clear();
        }
        let mut out = Vec::new();
        for (cx, cy) in view.chunks(size) {
            let rect = PointRect {
                x: cx * CHUNK,
                y: cy * CHUNK,
                w: CHUNK.min(size.0 - cx * CHUNK),
                h: CHUNK.min(size.1 - cy * CHUNK),
            };
            let texels = chunk_texels(points, lights, rect);
            if self.chunks.get(&(cx, cy)) != Some(&texels) {
                self.chunks.insert((cx, cy), texels.clone());
                out.push(ChunkUpload { rect, texels });
            }
        }
        out
    }

    /// Forgets the chunks of `uploads` (they never reached the device: the frame's terrain was not drawn), so a later
    /// frame uploads them again.
    pub fn forget(&mut self, uploads: &[ChunkUpload]) {
        for u in uploads {
            self.chunks.remove(&(u.rect.x / CHUNK, u.rect.y / CHUNK));
        }
    }
}

/// A rectangle's texels: each point's height and lit colour (zero where the map has no point).
pub fn chunk_texels(points: &impl TerrainPoints, lights: &TerrainLights, rect: PointRect) -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity((rect.w * rect.h) as usize);
    for y in rect.y..rect.y + rect.h {
        for x in rect.x..rect.x + rect.w {
            out.push(match points.point(x, y) {
                Some(p) => {
                    let [r, g, b] = lights.lit(p.normal, p.color);
                    [p.z, r, g, b]
                }
                None => [0.0; 4],
            });
        }
    }
    out
}

/// The frame's per-point facts over the visible window: (visibility, an underwater point's height with the water's
/// ripple, 1 when it has one, 0) per point, rows from the window's first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowUpload {
    pub rect: PointRect,
    pub texels: Vec<[f32; 4]>,
}

impl WindowUpload {
    /// The visibility of the point (x, y) of the map (1 outside the window: the skirts' fixed visibility).
    pub fn visibility(&self, x: u32, y: u32) -> f32 {
        let r = self.rect;
        if x < r.x || y < r.y || x >= r.x + r.w || y >= r.y + r.h {
            return 1.0;
        }
        self.texels[((y - r.y) * r.w + (x - r.x)) as usize][0]
    }
}

/// The water's ripple (`mWaterRipple0..2`): the clock's rate, the water's and the underwater terrain's heights.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ripple {
    pub time_rate: f32,
    pub water_height: f32,
    pub terrain_height: f32,
}

/// The height `TransformToCamera` gives the point (x, y) of height `z` at the water clock `time`: an underwater
/// point (below -0.5) moves with the wave (Some), the rest stay (None).
pub fn terrain_ripple((x, y): (u32, u32), z: f32, time: f32, ripple: Ripple) -> Option<f32> {
    if z >= -0.5 {
        return None;
    }
    let (fx, fy) = (x as f32, y as f32);
    let wave = (fx * fy + time).sin();
    Some(z - wave * ripple.terrain_height)
}

/// A window texel: the visibility, and the rippled height when there is one.
pub fn window_texel(visibility: f32, rippled: Option<f32>) -> [f32; 4] {
    water_texel(visibility, rippled, 0.0)
}

/// A window texel with the water's surface height at the point (the water pass reads it).
pub fn water_texel(visibility: f32, rippled: Option<f32>, water: f32) -> [f32; 4] {
    match rippled {
        Some(z) => [visibility, z, 1.0, water],
        None => [visibility, 0.0, 0.0, water],
    }
}

/// The water's surface height `TransformToCamera` gives the point (x, y) of terrain height `z` at the water clock
/// `time`: over sunken ground the wave around 0, over dry ground (a shore's water corner) the wave's half below 0.
pub fn water_height((x, y): (u32, u32), z: f32, time: f32, ripple: Ripple) -> f32 {
    let (fx, fy) = (x as f32, y as f32);
    let wave = (fx * fy + time).sin();
    if z < 0.0 {
        wave * ripple.water_height
    } else {
        (wave - 1.0) * ripple.water_height * 0.5
    }
}

/// Where a polygon corner is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CornerAt {
    /// a map point: its height and lit colour from the points texture, its visibility from the window
    Point(u32, u32),
    /// the water's surface over a map point: its height from the window (the wave)
    Water(u32, u32),
    /// a world point (the skirts, the cliffs, the empty view's black quads)
    World([f32; 3]),
}

/// A polygon corner's colour before the fog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CornerColor {
    /// the map point's lit colour
    Lit,
    Black,
    White,
    /// a constant colour (R, G, B bytes: the highlights')
    Constant([u8; 3]),
    /// the water's lit colour (the frame's, [`WaterDraw::color`])
    Water,
}

/// A polygon corner: where, its colour, the point whose visibility darkens it (None: fully visible), its alpha
/// (None: the fog's own, 1 - visibility, on black: the classic's negative alpha) and texture coordinate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainCorner {
    pub at: CornerAt,
    pub color: CornerColor,
    pub visibility: Option<(u32, u32)>,
    pub alpha: Option<f32>,
    pub uv: [f32; 2],
}

impl TerrainCorner {
    /// The corner as the vertex shader reads it: position (x, y, z) or the point's (x, y), flags (bit 0: a map
    /// point; bits 1-2: the colour; bit 3: visibility from a point; bit 4: the fog's alpha; bit 5: the water's
    /// height; bit 6: the water's colour), the visibility point, the alpha, the texture coordinate: 10 words.
    pub fn gpu(&self) -> [u32; 10] {
        let f = f32::to_bits;
        let (position, point_flag) = match self.at {
            CornerAt::Point(x, y) => ([f(x as f32), f(y as f32), 0], 1),
            CornerAt::Water(x, y) => ([f(x as f32), f(y as f32), 0], 1 | 32),
            CornerAt::World(p) => (p.map(f), 0),
        };
        let (color, constant, water_color) = match self.color {
            CornerColor::Lit => (0, 0, 0),
            CornerColor::Black => (1, 0, 0),
            CornerColor::White => (2, 0, 0),
            CornerColor::Constant([r, g, b]) => (3, u32::from_le_bytes([r, g, b, 0]), 0),
            CornerColor::Water => (0, 0, 64),
        };
        let (vx, vy, vis_flag) = self.visibility.map_or((0, 0, 0), |(x, y)| (x, y, 1));
        let fog_alpha = u32::from(self.alpha.is_none());
        let flags = point_flag | (color << 1) | (vis_flag << 3) | (fog_alpha << 4) | water_color;
        [
            position[0],
            position[1],
            position[2],
            flags,
            vx,
            vy,
            f(self.alpha.unwrap_or(0.0)),
            f(self.uv[0]),
            f(self.uv[1]),
            constant,
        ]
    }
}

/// One material's draw: its texture (None: untextured, the classic's material 0), its corners' range, and whether
/// it uses point filtering with 0.0 MIP bias (classic `load_cliff_textures` on space maps keeps `GETexture`'s default
/// point filter and 0.0 bias).
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialDraw {
    pub texture: Option<TextureId>,
    pub corners: std::ops::Range<u32>,
    pub point_sample: bool,
}

/// One batch of 3D terrain overlay lines (editor grid, map grid-run lines, or 3D polylines) drawn after highlights
/// as `LineList` with depth range 0..0, depth test LESS (no writes), and replace blending.
#[derive(Clone, Debug, PartialEq)]
pub struct LineDraw {
    pub texture: Option<TextureId>,
    pub corners: std::ops::Range<u32>,
}

/// Maximum number of line segments per grid-line / 3D-polyline draw (matches DX7's 0x4b0 = 1200 line cap).
pub const MAX_GRID_LINES: usize = 0x4b0;

/// How the terrain's textures are sampled: clamped, linear, MIP levels by point or linearly, anisotropic (GX's
/// texture filtering setting), the MIP bias.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainSampler {
    pub mip_linear: bool,
    pub anisotropy: u16,
    pub lod_bias: f32,
}

impl Default for TerrainSampler {
    fn default() -> Self {
        TerrainSampler { mip_linear: false, anisotropy: 1, lod_bias: -1.0 }
    }
}

impl TerrainSampler {
    /// The terrain textures' sampling (`EETerrainTable::LoadTexture`: MIP point, or linear when `trilinear`; bias
    /// -1) under GX's texture filtering setting (1: MIP linear; 2: and anisotropic, 8).
    pub fn for_settings(trilinear: bool, filtering: u32) -> TerrainSampler {
        TerrainSampler {
            mip_linear: trilinear || filtering >= 1,
            anisotropy: if filtering >= 2 { 8 } else { 1 },
            lod_bias: -1.0,
        }
    }
}

/// The linear fog over the view's depth (`SceneFog`): from `start` to `end`, towards `color` (bytes, as the device
/// got it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    pub start: f32,
    pub end: f32,
    pub color: [u8; 3],
}

/// The frame's terrain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainDraw {
    /// the point grid's size (the points texture's and the window texture's)
    pub points: (u32, u32),
    /// the chunks to upload before drawing
    pub chunks: Vec<ChunkUpload>,
    /// the visible window's visibility and ripple
    pub window: WindowUpload,
    pub corners: Vec<TerrainCorner>,
    pub draws: Vec<MaterialDraw>,
    /// the editor's brush and the map's coloured rectangles, drawn over the terrain without the depth test
    pub highlights: Vec<TerrainCorner>,
    /// 3D overlay line vertices (editor grid, map grid-run lines, terrain 3D polylines), drawn after highlights
    /// as `LineList` with depth range 0..0, depth test LESS (no writes), and replace blending
    pub grid_corners: Vec<TerrainCorner>,
    pub grid_draws: Vec<LineDraw>,
    pub sampler: TerrainSampler,
    /// no visible tile row: the scene draws two black quads in front of the camera instead ([`black_quads`])
    pub empty_view: bool,
    /// placed by the scene: the camera's inverse (world to camera) and camera to clip (y and z swapped, then the
    /// projection), as rows (column vectors); the view rectangle in pixels; the fog (None: off, the orthographic
    /// view)
    pub camera_inverse: [[f32; 4]; 4],
    pub camera_to_clip: [[f32; 4]; 4],
    pub viewport: [u32; 4],
    pub fog: Option<Fog>,
    /// the water over the terrain (R3.3: set at the water's scene, drawn by `Pass::Water` on the terrain's
    /// textures and camera); None: no water drawn
    pub water: Option<super::water::WaterDraw>,
}

/// One planned polygon as the terrain pass reads it (`GeVisiblePolygon` resolved to map points).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedPolygon {
    pub corners: [CornerAt; 3],
    /// the point each corner's visibility follows (None: fully visible)
    pub visibility: [Option<(u32, u32)>; 3],
    pub color: [CornerColor; 3],
    /// the plan's alphas (negative: the fog's own)
    pub alpha: [f32; 3],
    pub uv: [[f32; 2]; 3],
    pub material: u32,
}

/// The material map in its order: (the material's texture, its first index); `space`: the space map's materials
/// 1..8 (the cliffs) first.
pub fn material_order(map: &[(Option<TextureId>, u32)], space: bool) -> Vec<(Option<TextureId>, u32)> {
    let mut out = Vec::new();
    if space {
        out.extend(map.iter().filter(|(_, i)| *i > 0 && *i < 9));
    }
    out.extend(map.iter().filter(|(_, i)| !space || *i >= 9 || *i == 0));
    out
}

/// The polygons into corners, material by material in `order`: the first [`POLYGON_CAPACITY`] polygons, minus those
/// the classic skipped (every corner fully visible and transparent).
pub fn corners_by_material(
    polygons: &[PlannedPolygon],
    order: &[(Option<TextureId>, u32)],
    window: &WindowUpload,
) -> (Vec<TerrainCorner>, Vec<MaterialDraw>) {
    let polygons = &polygons[..polygons.len().min(POLYGON_CAPACITY)];
    let mut corners = Vec::new();
    let mut draws = Vec::new();
    for &(texture, material) in order {
        let start = corners.len() as u32;
        for p in polygons.iter().filter(|p| p.material == material) {
            let vis = p.visibility.map(|v| v.map_or(1.0, |(x, y)| window.visibility(x, y)));
            let shown = (0..3).any(|i| {
                let alpha = if p.alpha[i] >= 0.0 { p.alpha[i] } else { 1.0 - vis[i] };
                vis[i] < 1.0 || alpha > 0.0
            });
            if !shown {
                continue;
            }
            for i in 0..3 {
                corners.push(TerrainCorner {
                    at: p.corners[i],
                    color: p.color[i],
                    visibility: p.visibility[i],
                    alpha: (p.alpha[i] >= 0.0).then_some(p.alpha[i]),
                    uv: p.uv[i],
                });
            }
        }
        let end = corners.len() as u32;
        if end > start {
            draws.push(MaterialDraw { texture, corners: start..end, point_sample: false });
        }
    }
    (corners, draws)
}

/// The empty view's two black quads (no visible tile row: `Draw`'s other branch), from the camera (its
/// transformation, rows, column vectors) and the rear clipping distance.
pub fn black_quads(camera: &[[f32; 4]; 4], rear: f32) -> Vec<TerrainCorner> {
    let apply = |v: [f32; 3]| -> [f32; 3] {
        core::array::from_fn(|r| camera[r][0] * v[0] + camera[r][1] * v[1] + camera[r][2] * v[2])
    };
    let flat_normal = |mut v: [f32; 3]| {
        v[2] = 0.0;
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if len > 0.0 {
            v.map(|c| c / len)
        } else {
            v
        }
    };
    let forward = flat_normal(apply([0.0, 1.0, 0.0]));
    let right = flat_normal(apply([1.0, 0.0, 0.0]));
    let (x, y) = (camera[0][3], camera[1][3]);
    let scale = |v: [f32; 3], s: f32| [s * v[0], s * v[1], s * v[2]];
    let at = |base: [f32; 3], side: f32| {
        let o = scale(right, side);
        [o[0] + base[0], o[1] + base[1], o[2] + base[2]]
    };
    let origin = [x, y, 0.0];
    let near = {
        let o = scale(forward, 7.071067);
        [o[0] + x, o[1] + y, o[2]]
    };
    let far = {
        let o = scale(forward, (rear * rear + rear * rear).sqrt());
        [o[0] + x, o[1] + y, o[2]]
    };
    let p = [
        at(origin, -1000.0),
        at(origin, 1000.0),
        at(near, -1000.0),
        at(near, 1000.0),
        at(far, -1000.0),
        at(far, 1000.0),
    ];
    [2usize, 3, 0, 3, 1, 0, 4, 5, 2, 5, 3, 2]
        .into_iter()
        .map(|n| TerrainCorner {
            at: CornerAt::World(p[n]),
            color: CornerColor::Black,
            visibility: None,
            alpha: Some(1.0),
            uv: [0.0, 0.0],
        })
        .collect()
}

/// Rows times rows (column vectors: `a * b` applies b first).
pub fn multiply(a: &[[f32; 4]; 4], b: &[[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut out = [[0.0f32; 4]; 4];
    for (r, row) in out.iter_mut().enumerate() {
        for (k, cell) in row.iter_mut().enumerate() {
            *cell = (0..4).map(|j| a[r][j] * b[j][k]).sum();
        }
    }
    out
}

/// The scene's camera: its inverse (world to camera) and camera to clip (y and z swapped: GE's camera looks along
/// y, the device's along z; then the perspective, or the orthographic projection for the orthographic view), as rows.
pub fn scene_matrices(
    viewport: &crate::geval::viewport::GeViewport,
    orthographic: bool,
) -> ([[f32; 4]; 4], [[f32; 4]; 4]) {
    let mut swap = [[0.0f32; 4]; 4];
    swap[0][0] = 1.0;
    swap[1][2] = 1.0;
    swap[2][1] = 1.0;
    swap[3][3] = 1.0;
    let projection = if orthographic { viewport.orthographic_projection.m } else { viewport.perspective_projection.m };
    (viewport.camera_inverse.m, multiply(&projection, &swap))
}

/// The uniform block: the camera's inverse and camera to clip (by columns, as WGSL reads them), the half pixel and
/// the MIP bias, the fog (start, end, on) and its colour, the water's colour.
pub fn uniforms(t: &TerrainDraw) -> [f32; 48] {
    let mut out = [0.0f32; 48];
    for column in 0..4 {
        for row in 0..4 {
            out[column * 4 + row] = t.camera_inverse[row][column];
            out[16 + column * 4 + row] = t.camera_to_clip[row][column];
        }
    }
    let [_, _, w, h] = t.viewport;
    out[32] = if w != 0 { 1.0 / w as f32 } else { 0.0 };
    out[33] = if h != 0 { 1.0 / h as f32 } else { 0.0 };
    out[34] = t.sampler.lod_bias;
    if let Some(fog) = t.fog {
        out[36] = fog.start;
        out[37] = fog.end;
        out[38] = 1.0;
        out[40..43].copy_from_slice(&fog.color.map(|c| f32::from(c) / 255.0));
    }
    if let Some(water) = &t.water {
        out[44..47].copy_from_slice(&water.color);
    }
    out
}

/// The visible plan's window of points (its visible tiles' corners) inside a grid of `size` points; None without a
/// visible tile row.
pub fn plan_window(plan: &VisiblePlan, size: (u32, u32)) -> Option<PointRect> {
    if plan.rows.is_empty() {
        return None;
    }
    let side = crate::renderer::terrain_state::VISIBLE_SIDE as u32;
    let (x, y) = (plan.bottom_left_x, plan.bottom_left_y);
    if x >= size.0 || y >= size.1 {
        return None;
    }
    let w = plan.tile_width.saturating_add(2).min(side).min(size.0 - x);
    let h = plan.tile_height.saturating_add(2).min(side).min(size.1 - y);
    Some(PointRect { x, y, w, h })
}

/// The plan's terrain polygons on the map's points: a terrain corner `[a][b]` is the point (left + a, bottom + b),
/// darkened by its own visibility, lit; a skirt corner is its world point, black and fully visible; a cliff corner is
/// its world point, white, darkened by the visibility of the terrain point it follows. (A skirt's texture coordinates
/// are its slot's leftovers in the classic: it is untextured, so they read as 0 here.)
pub fn plan_polygons(plan: &VisiblePlan) -> Vec<PlannedPolygon> {
    let (x0, y0) = (plan.bottom_left_x, plan.bottom_left_y);
    let point = |a: u32, b: u32| (x0.wrapping_add(a), y0.wrapping_add(b));
    plan.terrain_polygons
        .iter()
        .map(|p| {
            let mut corners = [CornerAt::Point(0, 0); 3];
            let mut visibility = [None; 3];
            let mut color = [CornerColor::Lit; 3];
            for (i, v) in p.vertices.iter().enumerate() {
                match v.kind {
                    0 => {
                        let (x, y) = point(v.a, v.b);
                        corners[i] = CornerAt::Point(x, y);
                        visibility[i] = Some((x, y));
                    }
                    2 => {
                        let w = plan.edge_points.get(v.a as usize).copied().unwrap_or_default();
                        corners[i] = CornerAt::World([w.x, w.y, w.z]);
                        color[i] = CornerColor::Black;
                    }
                    _ => {
                        let w = plan.cliff_points.get(v.a as usize).copied().unwrap_or_default();
                        corners[i] = CornerAt::World([w.x, w.y, w.z]);
                        color[i] = CornerColor::White;
                        let k = v.a as usize * 2;
                        if let (Some(&a), Some(&b)) = (plan.cliff_links.get(k), plan.cliff_links.get(k + 1)) {
                            visibility[i] = Some(point(a, b));
                        }
                    }
                }
            }
            PlannedPolygon {
                corners,
                visibility,
                color,
                alpha: p.alpha,
                uv: if p.uv_set != 0 { p.uv } else { [[0.0; 2]; 3] },
                material: p.material,
            }
        })
        .collect()
}

/// The scene's facts placed on the frame's terrain: the camera of `viewport` (the frame's), its view rectangle, the
/// fog (start, end, colour; None: off), and for an empty view the black quads in front of the camera.
pub fn place_terrain(
    t: &mut TerrainDraw,
    viewport: &crate::geval::viewport::GeViewport,
    orthographic: bool,
    fog: Option<(f32, f32, [f32; 3])>,
) {
    let r = viewport.view_rectangle;
    (t.camera_inverse, t.camera_to_clip) = scene_matrices(viewport, orthographic);
    t.viewport = super::sky::viewport_pixels([r.left, r.top, r.right, r.bottom]);
    t.fog = fog.map(|(start, end, color)| Fog { start, end, color: super::sky::ambient_bytes(color) });
    if t.empty_view {
        t.corners = black_quads(&viewport.camera.m, viewport.rear_clipping_distance);
        t.draws = vec![MaterialDraw { texture: None, corners: 0..t.corners.len() as u32, point_sample: false }];
    }
}

/// A highlight (`DrawTerrainHighlight`): a translucent colour over every valid tile of `rect` (its members as the
/// classic read them: left, top, right, bottom tiles, inclusive) whose four corners are visible points; `window` is
/// the visible tiles' first column and row and their last (the classic's `start + width + 1`), `visible` a point's
/// visibility flag, `valid` a tile's.
pub fn highlight_corners(
    rect: [i32; 4],
    color: [f32; 3],
    opacity: f32,
    window: (u32, u32, u32, u32),
    visible: impl Fn(u32, u32) -> bool,
    valid: impl Fn(u32, u32) -> bool,
) -> Vec<TerrainCorner> {
    let byte = |v: f32| crate::geval::vertarr::float_to_long(v * 255.0) as u8;
    let constant = CornerColor::Constant(color.map(byte));
    let alpha = f32::from(byte(opacity)) / 255.0;
    let (start_x, start_y, end_x, end_y) = window;
    let (left, top, right, bottom) = (rect[0] as u32, rect[1] as u32, rect[2] as u32, rect[3] as u32);
    let mut out = Vec::new();
    for y in top..=bottom {
        for x in left..=right {
            let corners = [(0, 0), (0, 1), (1, 0), (1, 1)];
            if valid(x, y)
                && (start_x..=end_x).contains(&x)
                && (start_y..=end_y).contains(&y)
                && corners.iter().all(|&(dx, dy)| visible(x + dx, y + dy))
            {
                for (dx, dy) in [(0, 0), (0, 1), (1, 0), (0, 1), (1, 1), (1, 0)] {
                    out.push(TerrainCorner {
                        at: CornerAt::Point(x + dx, y + dy),
                        color: constant,
                        visibility: None,
                        alpha: Some(alpha),
                        uv: [0.0, 0.0],
                    });
                }
            }
        }
    }
    out
}

/// Editor terrain grid (`DrawTerrainGrid`): two red edge lines `(x, y) -> (x, y+1)` and `(x, y) -> (x+1, y)` for
/// every visible tile in `window = (start_x, start_y, end_x, end_y)` where `(x, y)`, `(x+1, y)`, and `(x, y+1)` are
/// all visible.
pub fn grid_corners(window: (u32, u32, u32, u32), visible: impl Fn(u32, u32) -> bool) -> Vec<TerrainCorner> {
    let (start_x, start_y, end_x, end_y) = window;
    let red = CornerColor::Constant([255, 0, 0]);
    let mut out = Vec::new();
    for y in start_y..end_y {
        for x in start_x..end_x {
            if visible(x, y) && visible(x + 1, y) && visible(x, y + 1) {
                for (dx, dy) in [(0, 0), (0, 1), (0, 0), (1, 0)] {
                    out.push(TerrainCorner {
                        at: CornerAt::Point(x + dx, y + dy),
                        color: red,
                        visibility: None,
                        alpha: Some(1.0),
                        uv: [0.0, 0.0],
                    });
                }
            }
        }
    }
    out
}

/// Map grid-run lines (`DrawGridLines`): at most [`MAX_GRID_LINES`] lines between visible tile corners inside
/// `window = (start_x, start_y, end_x, end_y)`, clamped to `z >= 0.0` (water surface), with texture V running from
/// `phase` to `phase + 1.0`. When `textured_replace` is true (matching `AreaEffect`'s `STAGE_OP_TEXTURE`), corners
/// are white so `texture * color == texture`; otherwise red.
pub fn grid_line_corners(
    lines: &[[i32; 4]],
    phase: f32,
    textured_replace: bool,
    window: (u32, u32, u32, u32),
    visible: impl Fn(u32, u32) -> bool,
    height: impl Fn(u32, u32) -> f32,
) -> Vec<TerrainCorner> {
    let (start_x, start_y, end_x, end_y) = window;
    let color = if textured_replace { CornerColor::White } else { CornerColor::Constant([255, 0, 0]) };
    let end_v = phase + 1.0;
    let in_range = |v: u32, start: u32, end: u32| v >= start && v < end;
    let clamp_z = |z: f32| if z >= 0.0 { z } else { 0.0 };
    let mut out = Vec::new();
    for line in &lines[..lines.len().min(MAX_GRID_LINES)] {
        let (x1, y1, x2, y2) = (line[0] as u32, line[1] as u32, line[2] as u32, line[3] as u32);
        if !in_range(x1, start_x, end_x) || !in_range(x2, start_x, end_x) {
            continue;
        }
        if !in_range(y1, start_y, end_y) || !in_range(y2, start_y, end_y) {
            continue;
        }
        if !visible(x1, y1) || !visible(x2, y2) {
            continue;
        }
        let z1 = clamp_z(height(x1, y1));
        let z2 = clamp_z(height(x2, y2));
        out.push(TerrainCorner {
            at: CornerAt::World([x1 as f32, y1 as f32, z1]),
            color,
            visibility: None,
            alpha: Some(1.0),
            uv: [0.0, phase],
        });
        out.push(TerrainCorner {
            at: CornerAt::World([x2 as f32, y2 as f32, z2]),
            color,
            visibility: None,
            alpha: Some(1.0),
            uv: [0.0, end_v],
        });
    }
    out
}

/// Textured 3D polyline (`Draw3DLine`): at most [`MAX_GRID_LINES`] segments from `points` (`[x, y, z, v_advance]`),
/// advancing and wrapping texture V identically to DX7's `draw_3d_line`.
pub fn polyline_3d_corners(points: &[[f32; 4]], initial_v: f32, textured_replace: bool) -> Vec<TerrainCorner> {
    if points.len() < 2 {
        return Vec::new();
    }
    let count = points.len().min(MAX_GRID_LINES + 1);
    let color = if textured_replace { CornerColor::White } else { CornerColor::Constant([255, 0, 0]) };
    let mut out = Vec::with_capacity((count - 1) * 2);
    let mut tv = initial_v;
    for i in 1..count {
        let a = points[i - 1];
        let b = points[i];
        out.push(TerrainCorner {
            at: CornerAt::World([a[0], a[1], a[2]]),
            color,
            visibility: None,
            alpha: Some(1.0),
            uv: [0.0, tv],
        });
        tv += a[3];
        out.push(TerrainCorner {
            at: CornerAt::World([b[0], b[1], b[2]]),
            color,
            visibility: None,
            alpha: Some(1.0),
            uv: [0.0, tv],
        });
        if tv <= -1.0 {
            tv = tv.ceil() - tv;
        } else if tv > 1.0 {
            tv -= tv.floor();
        }
    }
    out
}
