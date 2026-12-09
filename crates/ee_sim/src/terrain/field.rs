//! The terrain the simulation owns (`GETerrainMesh`'s data, moved out of the renderer's terrain mesh, R0 of
//! docs/progress/renderer-simplification-plan.md): the diamond-shaped height field (the point and tile rows), the
//! map-edge planes and edge sums, the space tile count, the height range, the colour sets and the colour fractal that
//! picks a point's colour index, and the water's colour set and depth scale. Every edit of `GETerrainMesh.cpp` that
//! changes these is here, in the original's order; the renderer's terrain state (`ee_render::renderer::terrain_state`) keeps
//! only the frame it draws and reads this field.
//!
//! Reads of a point or a tile go through the row table unchecked, as the header's inlines did (an index off its row
//! is the caller's error, as it was).

use std::fmt;
use std::sync::atomic::{AtomicU32, Ordering};

use ee_base::fs::field_io::FieldIo;
use ee_base::math::types::{Ge3DLine, Ge3DPlane, Ge3DPoint, GeVector};
use ee_base::math::um::lrintf;
use ee_base::util::fractal::EeUtilFractal;

use crate::terrain::mesh::{self, GeTerrainLoad, GeTmTile};
use crate::terrain::view::{edge_planes, GeTerrainView, GeTmPoint, GeTmRow};

/// `kWaterInfoWater`, `kWaterInfoWaterMask`, `kWaterInfoSpace`.
const WATER: u8 = 1;
const WATER_MASK: u8 = 0x7f;
const SPACE: u8 = 0x80;

/// A registered colour set (`RegisterColorSet`'s id: its index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorSetId(pub u32);

/// An edge of the map's diamond (`any`: one of the four).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapEdge {
    Any,
    Left,
    Top,
    Right,
    Bottom,
}

/// The colour fractal a point's colour is picked by (`U2DFractal(64, 0.0f, 10.5f, seed)`).
pub trait ColourFractal: Send + Sync {
    /// `GetValue(x, y)`.
    fn value(&self, x: u32, y: u32) -> f32;
    /// `ComputeFractal(0.0f, 10.5f, seed)`.
    fn compute(&mut self, seed: u32);
}

impl ColourFractal for EeUtilFractal {
    fn value(&self, x: u32, y: u32) -> f32 {
        EeUtilFractal::value(self, x, y)
    }
    fn compute(&mut self, seed: u32) {
        EeUtilFractal::compute(self, 0.0, 10.5, seed);
    }
}

/// The quantized normal of `v` (`GEVector::GetQuantizedVersion`), the C++'s verify (and NULL) when none.
fn quantized(v: GeVector) -> Option<&'static GeVector> {
    let q = ee_base::math::ffi::quantized_vector(v);
    if q.is_none() {
        ee_base::error::verify("GE3DPoint.h", 383, "theVector != NULL");
    }
    q
}

/// Last frame's terrain visibility statistics published by the renderer for ambient audio and UI reads.
#[derive(Debug, Default)]
struct VisibilityStats {
    num_visible_tiles: AtomicU32,
    visible_water_bits: AtomicU32,
    visible_space_bits: AtomicU32,
}

/// The terrain of a map.
pub struct TerrainField {
    /// `mPointRows` (each row owns its points).
    point_rows: Vec<GeTmRow<GeTmPoint>>,
    /// `mTileRows` (each row owns its tiles).
    tile_rows: Vec<GeTmRow<GeTmTile>>,
    /// front, back, left, right
    planes: [Ge3DPlane; 4],
    /// left, top, right, bottom: x + y, y - x, x + y, x - y on each edge
    edges: [i32; 4],
    color_sets: Vec<Vec<u32>>,
    fractal: Option<Box<dyn ColourFractal>>,
    fractal_seed: u32,
    space_tile_count: u32,
    water_texture_scale: f32,
    water_color_set_id: u32,
    minimum_z: f32,
    maximum_z: f32,
    playable_width: i32,
    playable_height: i32,
    visibility: VisibilityStats,
}

impl fmt::Debug for TerrainField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TerrainField")
            .field("playable_width", &self.playable_width)
            .field("playable_height", &self.playable_height)
            .field("tile_rows", &self.tile_rows.len())
            .field("space_tile_count", &self.space_tile_count)
            .finish_non_exhaustive()
    }
}

impl Default for TerrainField {
    /// No rows and no fractal: a map before its terrain is made.
    fn default() -> Self {
        let mut planes = [Ge3DPlane::default(); 4];
        for plane in planes.iter_mut() {
            plane.normal.z = 1.0;
        }
        Self {
            point_rows: Vec::new(),
            tile_rows: Vec::new(),
            planes,
            edges: [0; 4],
            color_sets: Vec::new(),
            fractal: None,
            fractal_seed: 0,
            space_tile_count: 0,
            water_texture_scale: -0.71428573,
            water_color_set_id: 0,
            minimum_z: f32::MAX,
            maximum_z: -f32::MAX,
            playable_width: 0,
            playable_height: 0,
            visibility: VisibilityStats::default(),
        }
    }
}

impl TerrainField {
    /// `GETerrainMesh()`'s terrain: empty, with a 64 x 64 colour fractal seeded from the clock (1 under the
    /// simulation capture, `EE_SIM_CAPTURE`: TEST ONLY, the app lane's MAPC and MMPX).
    pub fn new() -> Self {
        let seed = if std::env::var_os("EE_SIM_CAPTURE").is_some() { 1 } else { ee_base::time::ee_time_get() };
        let mut fractal = Box::new(EeUtilFractal::new(64));
        ColourFractal::compute(fractal.as_mut(), seed);
        Self::with_fractal(seed, fractal)
    }

    /// An empty terrain over the given fractal, already computed from `seed`.
    pub fn with_fractal(seed: u32, fractal: Box<dyn ColourFractal>) -> Self {
        Self { fractal: Some(fractal), fractal_seed: seed, ..Self::default() }
    }

    /// The view the queries read: the rows and the four planes.
    pub fn view(&self) -> GeTerrainView<'_> {
        GeTerrainView { point_rows: &self.point_rows, tile_rows: &self.tile_rows, planes: &self.planes }
    }

    pub fn point_rows(&self) -> &[GeTmRow<GeTmPoint>] {
        &self.point_rows
    }

    pub fn tile_rows(&self) -> &[GeTmRow<GeTmTile>] {
        &self.tile_rows
    }

    /// The map-edge planes: front, back, left, right.
    pub fn planes(&self) -> &[Ge3DPlane; 4] {
        &self.planes
    }

    /// The edge sums: left, top, right, bottom.
    pub fn edges(&self) -> [i32; 4] {
        self.edges
    }

    pub fn space_tile_count(&self) -> u32 {
        self.space_tile_count
    }

    /// `GetIsSpaceMap`.
    pub fn is_space_map(&self) -> bool {
        self.space_tile_count > 0
    }

    pub fn tile_row_count(&self) -> usize {
        self.tile_rows.len()
    }

    pub fn minimum_z(&self) -> f32 {
        self.minimum_z
    }

    pub fn maximum_z(&self) -> f32 {
        self.maximum_z
    }

    pub fn fractal_seed(&self) -> u32 {
        self.fractal_seed
    }

    /// The point at map (x, y) (`GetZ`, `GetColorTableIndex`, `GetVertexNormal` read it).
    pub fn point(&self, x: u32, y: u32) -> &GeTmPoint {
        let row = &self.point_rows[y as usize];
        &row.items[x.wrapping_sub(row.start) as usize]
    }

    fn point_mut(&mut self, x: u32, y: u32) -> &mut GeTmPoint {
        let row = &mut self.point_rows[y as usize];
        &mut row.items[x.wrapping_sub(row.start) as usize]
    }

    /// `GetZ(x, y)`.
    pub fn z(&self, x: u32, y: u32) -> f32 {
        self.point(x, y).z
    }

    /// The tile at map (x, y) (`GetTextureSetID`, `GetWaterInfo`, `GetIsWaterTile` read it).
    pub fn tile(&self, x: u32, y: u32) -> &GeTmTile {
        let row = &self.tile_rows[y as usize];
        &row.items[x.wrapping_sub(row.start) as usize]
    }

    fn tile_mut(&mut self, x: u32, y: u32) -> &mut GeTmTile {
        let row = &mut self.tile_rows[y as usize];
        &mut row.items[x.wrapping_sub(row.start) as usize]
    }

    /// `GetIsValidPoint`.
    pub fn is_valid_point(&self, x: u32, y: u32) -> bool {
        match self.point_rows.get(y as usize) {
            Some(row) => x.wrapping_sub(row.start) < row.count,
            None => false,
        }
    }

    /// `GetIsValidTile`.
    pub fn is_valid_tile(&self, x: u32, y: u32) -> bool {
        match self.tile_rows.get(y as usize) {
            Some(row) => x.wrapping_sub(row.start) < row.count,
            None => false,
        }
    }

    /// `GetIsWaterTile` (the tile exists).
    pub fn is_water_tile(&self, x: u32, y: u32) -> bool {
        self.tile(x, y).water_info & WATER_MASK != 0
    }

    /// `GetIsSpaceTile(x, y)`: false off the map.
    pub fn is_space_tile(&self, x: u32, y: u32) -> bool {
        self.is_valid_tile(x, y) && self.tile(x, y).water_info & SPACE != 0
    }

    /// `GetIsEdgeTile` (`MapEdge::Any`), `GetIsLeftEdgeTile`, `GetIsTopEdgeTile`, `GetIsRightEdgeTile`,
    /// `GetIsBottomEdgeTile`.
    pub fn is_edge_tile(&self, x: i32, y: i32, edge: MapEdge) -> bool {
        let e = &self.edges;
        let left = x.wrapping_add(y) == e[0];
        let top = y.wrapping_sub(x) == e[1];
        let right = x.wrapping_add(y) == e[2];
        let bottom = x.wrapping_sub(y) == e[3];
        match edge {
            MapEdge::Any => left || top || right || bottom,
            MapEdge::Left => left,
            MapEdge::Top => top,
            MapEdge::Right => right,
            MapEdge::Bottom => bottom,
        }
    }

    // ---- the queries

    /// `GetMeshZ(x, y)` (the tile under the position exists).
    pub fn mesh_z(&self, x: f32, y: f32) -> f32 {
        self.view().mesh_z(x, y)
    }

    /// `GetMeshNormal(x, y)`.
    pub fn mesh_normal(&self, x: f32, y: f32) -> GeVector {
        self.view().mesh_normal(x, y)
    }

    /// `GetClosestTile(point)`.
    pub fn closest_tile_to_point(&self, point: Ge3DPoint) -> (i32, i32) {
        self.view().closest_tile_to_point(point)
    }

    /// `GetClosestTile(line)`.
    pub fn closest_tile_to_line(&self, line: &Ge3DLine) -> (i32, i32) {
        self.view().closest_tile_to_line(line)
    }

    /// `Intersects(line, distance)`: the hit, and the distance the C++ last wrote (None: never written).
    pub fn intersects(&self, line: &Ge3DLine) -> (bool, Option<f32>) {
        self.view().intersects(line)
    }

    /// The hit distance when the line hits the terrain.
    pub fn intersects_line(&self, line: &Ge3DLine) -> Option<f32> {
        let (hit, d) = self.view().intersects(line);
        hit.then_some(d).flatten()
    }

    // ---- the edits

    /// `CreateFlatMesh(width, height)`: a flat diamond of tiles, every height 0 and every normal straight up.
    pub fn create_flat_mesh(&mut self, width: i32, height: i32) {
        let normal = quantized(GeVector { x: 0.0, y: 0.0, z: 1.0 });
        self.space_tile_count = 0;
        self.playable_width = width;
        self.playable_height = height;
        let layout = mesh::flat_mesh(width, height);
        self.edges = [layout.left_edge, layout.top_edge, layout.right_edge, layout.bottom_edge];
        self.tile_rows = layout
            .tile_rows
            .iter()
            .map(|&(start, end)| {
                GeTmRow::new(start, vec![GeTmTile::default(); end.wrapping_sub(start).wrapping_add(1) as usize])
            })
            .collect();
        let fresh = GeTmPoint { z: 0.0, normal, color_table_index: 0 };
        self.point_rows = layout
            .point_rows
            .iter()
            .map(|&(start, end)| GeTmRow::new(start, vec![fresh; end.wrapping_sub(start).wrapping_add(1) as usize]))
            .collect();
        self.planes = edge_planes(&self.tile_rows);
        self.minimum_z = 0.0;
        self.maximum_z = 0.0;
    }

    /// `SetZ(x, y, z)`: the height, widening the height range (`min`/`max` as the macros compare).
    pub fn set_z(&mut self, x: u32, y: u32, z: f32) {
        self.point_mut(x, y).z = z;
        self.minimum_z = if self.minimum_z < z { self.minimum_z } else { z };
        self.maximum_z = if self.maximum_z > z { self.maximum_z } else { z };
    }

    /// `SetColorFromColorTableIndex(x, y, index)`.
    pub fn set_color_index(&mut self, x: u32, y: u32, index: u8) {
        self.point_mut(x, y).color_table_index = index;
    }

    /// `ComputeVertexNormal(x, y)`: the point's normal from its neighbours' heights, quantized.
    pub fn compute_vertex_normal(&mut self, x: u32, y: u32) {
        let normal = mesh::vertex_normal(&self.point_rows, x, y);
        self.point_mut(x, y).normal = quantized(normal);
    }

    /// `ComputeShorelines(x, y)`: the tile's shoreline bits from its eight neighbours.
    pub fn compute_shorelines(&mut self, x: u32, y: u32) {
        if let Some(bits) = self.view().shoreline(self.space_tile_count > 0, x, y) {
            self.set_water_info(x, y, bits);
        }
    }

    /// `SetWaterInfo(x, y, info)`: the space bit kept.
    pub fn set_water_info(&mut self, x: u32, y: u32, info: u8) {
        let t = self.tile_mut(x, y);
        t.water_info = (t.water_info & SPACE) | info;
    }

    /// `SetIsWater(x, y, water)`: on a map without space, the water bits cleared to water or land.
    pub fn set_is_water(&mut self, x: u32, y: u32, water: bool) {
        if self.space_tile_count == 0 {
            let t = self.tile_mut(x, y);
            t.water_info &= SPACE;
            if water {
                t.water_info |= WATER;
            }
        }
    }

    /// `SetIsSpace(x, y, space)`: the space bit and count, then the shorelines of the tile and its eight neighbours.
    pub fn set_is_space(&mut self, x: u32, y: u32, space: bool) {
        let info = self.tile(x, y).water_info;
        if space {
            if info & SPACE == 0 {
                self.tile_mut(x, y).water_info |= SPACE;
                self.space_tile_count = self.space_tile_count.wrapping_add(1);
                self.shorelines_around(x, y);
            }
        } else if info & SPACE != 0 {
            self.tile_mut(x, y).water_info &= WATER_MASK;
            self.shorelines_around(x, y);
            self.space_tile_count = self.space_tile_count.wrapping_sub(1);
        }
    }

    /// The shorelines of the valid tiles from (x - 1, y - 1) to (x + 1, y + 1), as the original's unsigned loops
    /// (which run no row at all for y = 0, and no column for x = 0).
    fn shorelines_around(&mut self, x: u32, y: u32) {
        let mut ty = y.wrapping_sub(1);
        while ty <= y.wrapping_add(1) {
            let mut tx = x.wrapping_sub(1);
            while tx <= x.wrapping_add(1) {
                if self.is_valid_tile(tx, ty) {
                    self.compute_shorelines(tx, ty);
                }
                tx = tx.wrapping_add(1);
                if tx == 0 {
                    break;
                }
            }
            ty = ty.wrapping_add(1);
            if ty == 0 {
                break;
            }
        }
    }

    /// `ReferenceTile(x, y)`: one more viewer (a first viewer makes 2, as the original).
    pub fn reference_tile(&mut self, x: u32, y: u32) {
        let t = self.tile_mut(x, y);
        t.reference_count = if t.reference_count > 0 { t.reference_count.wrapping_add(1) } else { 2 };
    }

    /// `DereferenceTile(x, y)`.
    pub fn dereference_tile(&mut self, x: u32, y: u32) {
        let t = self.tile_mut(x, y);
        t.reference_count = t.reference_count.wrapping_sub(1);
    }

    /// `SetTileReferenceCount(x, y, count)`.
    pub fn set_tile_reference_count(&mut self, x: u32, y: u32, count: u16) {
        self.tile_mut(x, y).reference_count = count;
    }

    /// `SetTextureSet(x, y, id)`.
    pub fn set_texture_set(&mut self, x: u32, y: u32, id: u8) {
        self.tile_mut(x, y).texture_set_id = id;
    }

    /// `RegisterColorSet(set, id)`: returns the new set's id.
    pub fn register_color_set(&mut self, colors: &[u32]) -> ColorSetId {
        let id = ColorSetId(self.color_sets.len() as u32);
        self.color_sets.push(colors.to_vec());
        id
    }

    /// `SetColorSet(x, y, id)`: the point's colour from colour set `id`, picked by the fractal at the point (the
    /// point and the set exist).
    pub fn set_color_set(&mut self, x: u32, y: u32, set: ColorSetId) {
        let id = set.0;
        let count = self.color_sets[id as usize].len() as u32;
        let value = self.fractal.as_ref().map_or(0.0, |f| f.value(x & 63, y & 63));
        let index = lrintf(value * (count as f32 - 1.0));
        let color = self.color_sets[id as usize].get(index as usize).copied().unwrap_or(0);
        self.point_mut(x, y).color_table_index = color as u8;
    }

    /// `SetWaterColorSet(x, y)`: the point's colour from the water colour set by its scaled depth.
    pub fn set_water_color_set(&mut self, x: u32, y: u32) {
        let z = self.point(x, y).z;
        let set = &self.color_sets[self.water_color_set_id as usize];
        let index = mesh::water_color_index(self.water_texture_scale, z, set.len() as u32);
        let color = set.get(index as usize).copied().unwrap_or(0) as u8;
        self.point_mut(x, y).color_table_index = color;
    }

    /// `SetGlobalWaterState`'s terrain part: the water's colour set and depth scale (`1 / scale`), then every
    /// underwater point recoloured.
    pub fn set_water_colors(&mut self, set: ColorSetId, scale: f32) {
        self.water_color_set_id = set.0;
        self.water_texture_scale = 1.0 / scale;
        for j in 0..self.point_rows.len() {
            let (start, count) = (self.point_rows[j].start, self.point_rows[j].count);
            for i in 0..count {
                if self.point_rows[j].items[i as usize].z < 0.0 {
                    self.set_water_color_set(start.wrapping_add(i), j as u32);
                }
            }
        }
    }

    // ---- the file codec

    /// `Load(major, minor, file)`: the map size (then a flat mesh of it), each tile's texture set (an id whose
    /// `valid_sets` entry is 0, an unregistered set, becomes 0) and water info, each point's height and colour, the
    /// fractal seed (the fractal recomputed from it), then every normal; returns the first read error.
    pub fn load(&mut self, io: &mut impl FieldIo, valid_sets: &[u8; 256]) -> i32 {
        let result = mesh::load_size(io, &mut self.playable_width, &mut self.playable_height);
        if result != 0 {
            return result;
        }
        let (w, h) = (self.playable_width, self.playable_height);
        self.create_flat_mesh(w, h);
        let mut state = GeTerrainLoad {
            space_tile_count: self.space_tile_count,
            minimum_z: self.minimum_z,
            maximum_z: self.maximum_z,
            fractal_seed: self.fractal_seed,
            compute_fractal: false,
        };
        let result = mesh::load_body(io, &mut self.tile_rows, &mut self.point_rows, valid_sets, &mut state);
        self.space_tile_count = state.space_tile_count;
        self.minimum_z = state.minimum_z;
        self.maximum_z = state.maximum_z;
        self.fractal_seed = state.fractal_seed;
        if state.compute_fractal {
            if let Some(f) = self.fractal.as_mut() {
                f.compute(state.fractal_seed);
            }
        }
        for j in 0..self.point_rows.len() {
            let (start, count) = (self.point_rows[j].start, self.point_rows[j].count);
            for i in 0..count {
                self.compute_vertex_normal(start.wrapping_add(i), j as u32);
            }
        }
        result
    }

    /// `Save(file)`: the map size, the tiles, the points and the fractal seed; returns the first write error.
    pub fn save(&self, io: &mut impl FieldIo) -> i32 {
        mesh::save(io, &self.view(), (self.playable_width, self.playable_height), self.fractal_seed)
    }

    /// Publishes the last frame's visible tile count from the renderer.
    pub fn set_visible_tile_count(&self, count: u32) {
        self.visibility.num_visible_tiles.store(count, Ordering::Relaxed);
    }

    /// Publishes the last frame's visible water and space shares from the renderer.
    pub fn set_visible_percentages(&self, water: f32, space: f32) {
        self.visibility.visible_water_bits.store(water.to_bits(), Ordering::Relaxed);
        self.visibility.visible_space_bits.store(space.to_bits(), Ordering::Relaxed);
    }

    /// The last frame's visible tile count (`NumVisibleTiles`).
    pub fn num_visible_tiles(&self) -> u32 {
        self.visibility.num_visible_tiles.load(Ordering::Relaxed)
    }

    /// The last frame's visible water tile share (`VisibleWaterPercentage`).
    pub fn visible_water_percentage(&self) -> f32 {
        f32::from_bits(self.visibility.visible_water_bits.load(Ordering::Relaxed))
    }

    /// The last frame's visible space tile share (`VisibleSpacePercentage`).
    pub fn visible_space_percentage(&self) -> f32 {
        f32::from_bits(self.visibility.visible_space_bits.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
#[path = "field_tests.rs"]
mod tests;
