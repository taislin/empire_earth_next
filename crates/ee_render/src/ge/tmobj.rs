//! `GETerrainMesh` as a whole Rust object (R4.3, eleventh part): the diamond-shaped height field (the point and tile
//! rows), the registered texture and colour sets, the colour table, the map-edge planes, the water state, and the
//! visible frame (the render vertex and polygon arrays, the materials, the skirt and cliff vertices, the visible
//! rows and point flags), with every method of GETerrainMesh.cpp and every accessor of its header.
//!
//! As `fbobj.rs`: the C++ `GETerrainMesh` stays the type the map, the simulation and the renderer use; its methods
//! are one-line forwarders and its only member is this object. Every call the original made on another object (the
//! clock, the colour fractal, the quantized normals, the texture sets and the textures' references) is one host
//! operation (`EeGeTmOp`, `GETerrainMesh::Host`), in the original's order. The queries, the codec, the flat layout,
//! the shorelines, the fog of war, the water grid and the visible plan are `terrain.rs`'s, `terrain_mesh.rs`'s,
//! `terrain_volume.rs`'s and `terrain_visible.rs`'s, over a `GeTerrainView` of this object's rows.
//!
//! Reads of a point or a tile go through the row table unchecked, as the header's inlines did (an index off its
//! row is the caller's error, as it was).

// `c_ulong` is `u32` here but `u64` on LP64: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ge::io::{CppFileIo, FieldIo};
use crate::ge::terrain::{edge_planes, GeTerrainView, GeTmPoint, GeTmRow};
use crate::ge::terrain_mesh::{self, GeTerrainFog, GeTerrainLoad, GeTmTile, WATER_GRID};
use crate::ge::terrain_visible::{self, GeTextureSetView, GeVisibleInput, GeVisiblePolygon};
use crate::ge::terrain_volume;
use crate::ge::viewport::GeViewport;
use ee_base::math::types::{Ge3DLine, Ge3DPlane, Ge3DPoint, GeVector};
use ee_base::math::um::lrintf;

/// `GETM_VISIBLE_POINTS`: the side of the visible point arrays.
pub const EE_GE_TM_SIDE: usize = 257;
const SIDE: usize = EE_GE_TM_SIDE;
/// The polygon arrays' capacities (`mTerrainPolygons[12000]`, `mWaterPolygons[5000]`).
const TERRAIN_POLYGONS: usize = 12000;
const WATER_POLYGONS: usize = 5000;
/// `kWaterInfoWater`, `kWaterInfoWaterMask`, `kWaterInfoSpace`.
const WATER: u8 = 1;
const WATER_MASK: u8 = 0x7f;
const SPACE: u8 = 0x80;
/// Every clip flag (a skirt or cliff vertex starts clipped everywhere).
const ALL_CLIPPED: u32 = 0x3f;
const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

/// The calls a terrain mesh makes on other objects. `obj` is the object called; `a`, `b` as each says.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeTmOp {
    /// `TMGetTime()`.
    Time = 1,
    /// `new U2DFractal(64, 0.0f, 10.5f, a)` -> the fractal.
    FractalNew,
    /// `delete (U2DFractal*)obj`.
    FractalDelete,
    /// `obj->GetValue(b >> 16, b & 0xffff)` into `*(float*)a`.
    FractalValue,
    /// `obj->ComputeFractal(0.0f, 10.5f, a)`.
    FractalCompute,
    /// `((const GEVector*)a)->GetQuantizedVersion()` -> the quantized vector.
    Quantize,
    /// `delete (GETextureSet*)obj`.
    SetDelete,
    /// `obj->GetNumTexturesInWidth()` (a texture set).
    SetWidth,
    /// `obj->GetNumTexturesInHeight()`.
    SetHeight,
    /// `obj->GetTextureTileCoverage()`.
    SetCoverage,
    /// `obj->GetTexture(a, b)`.
    SetTexture,
    /// `obj->GetTextureAt(a, b)`.
    SetTextureAt,
    /// `obj->Reference()` (a texture).
    TexReference,
    /// `obj->Dereference()` (a texture).
    TexDereference,
}

/// The mesh's calls that end in Rust, made here rather than through the C++ host (a test's fake host answers them
/// instead): the clock (`TMGetTime`: ee_base's), the fractals (`U2DFractal`'s members are one call each of ee_base's
/// fractal, so a fractal here is the `EeUtilFractal` itself, made and freed by its own calls), a texture set's reads
/// (`GETextureSet`'s accessors over its Rust set, read in place: `cppobj.rs` plain) and a texture's `Reference()`.
///
/// # Safety
/// The operation's arguments are as `EeGeTmOp` describes; a fractal is one `FractalNew` made.
unsafe fn direct_op(op: EeGeTmOp, obj: usize, a: isize, b: isize) -> Option<isize> {
    if cfg!(test) {
        return None;
    }
    use crate::ge::cppobj;
    use crate::ge::texset::{ee_ge_tset_get, ee_ge_tset_size, EeGeTextureSet};
    use ee_base::util::fractal::EeUtilFractal;
    let fractal = obj as *mut EeUtilFractal;
    // SAFETY (every use): the caller's contract
    let set = || unsafe { cppobj::plain::<EeGeTextureSet>(obj) };
    // SAFETY (each call): the caller's contract
    unsafe {
        Some(match op {
            EeGeTmOp::Time => ee_base::time::ee_time_get() as isize,
            EeGeTmOp::FractalNew => {
                let mut f = Box::new(EeUtilFractal::new(64));
                f.compute(0.0, 10.5, a as u32);
                Box::into_raw(f) as isize
            }
            EeGeTmOp::FractalDelete => {
                if !fractal.is_null() {
                    drop(Box::from_raw(fractal));
                }
                0
            }
            EeGeTmOp::FractalValue => {
                *(a as *mut f32) = (*fractal).value((b >> 16) as u32, (b & 0xffff) as u32);
                0
            }
            EeGeTmOp::FractalCompute => {
                (*fractal).compute(0.0, 10.5, a as u32);
                0
            }
            EeGeTmOp::SetWidth => ee_ge_tset_size(&*set(), 0) as isize,
            EeGeTmOp::SetHeight => ee_ge_tset_size(&*set(), 1) as isize,
            EeGeTmOp::SetCoverage => ee_ge_tset_size(&*set(), 2) as isize,
            EeGeTmOp::SetTexture => ee_ge_tset_get(&*set(), a as u32, b as u32, true) as isize,
            EeGeTmOp::SetTextureAt => ee_ge_tset_get(&*set(), a as u32, b as u32, false) as isize,
            EeGeTmOp::Quantize => match ee_base::math::ffi::quantized_vector(*(a as *const GeVector)) {
                Some(q) => core::ptr::from_ref(q) as isize,
                None => {
                    ee_base::error::verify("GE3DPoint.h", 383, "theVector != NULL");
                    0
                }
            },
            EeGeTmOp::TexReference => {
                cppobj::reference(obj);
                0
            }
            EeGeTmOp::TexDereference => {
                crate::ge::texobj_tex::ee_ge_tex_dereference(cppobj::counted(obj));
                0
            }
            _ => return None,
        })
    }
}

/// The host: `owner` is the C++ terrain mesh of the object calling.
pub type EeGeTmHostFn = unsafe fn(owner: *mut c_void, op: EeGeTmOp, obj: *mut c_void, a: isize, b: isize) -> isize;

/// `GETerrainMesh::GETMRenderVertex` (sizeof 0x28 on the original's 32 bits): the rasterizer fills the point and
/// colour; the mesh writes the fog of war's visibility and, for a cliff vertex, the terrain visibility it copies.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeGeTmRenderVertex {
    pub point: Ge3DPoint,
    pub color: [f32; 3],
    pub visibility: f32,
    pub fog: f32,
    pub clip_flags: u32,
    pub linked_visibility: *mut f32,
}

/// `GETerrainMesh::GETMPolygon`: a visible triangle.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeGeTmPolygon {
    pub vertices: [*mut EeGeTmRenderVertex; 3],
    pub alpha: [f32; 3],
    pub uv: [[f32; 2]; 3],
}

/// `GETerrainMesh::GETMMaterialView`: a material of the frame as the renderer reads it.
#[derive(Clone, Copy, Debug)]
pub struct EeGeTmMaterialView {
    pub texture: *mut c_void,
    pub polygons: *mut *mut EeGeTmPolygon,
    pub polygon_count: usize,
    pub indices: *mut *mut EeGeTmPolygon,
    pub indices_length: usize,
    pub strips: *mut *mut EeGeTmPolygon,
    pub strips_length: usize,
}

/// The mesh's scalars and lists read through `ee_ge_tm_get` (`unsigned long`) and `ee_ge_tm_get_f` (`float`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeTmVal {
    GlobalWaterSetId = 1,
    NumVisibleTiles,
    VisibleTileRows,
    VisiblePolyCount,
    TerrainMaterialCount,
    WaterMaterialCount,
    SpaceCliffTextureCount,
    EdgeVertexCount,
    CliffVertexCount,
    BottomLeftX,
    BottomLeftY,
    VisibleTileWidth,
    VisibleTileHeight,
    TileRowCount,
    SpaceTileCount,
    /// floats
    MinimumZ,
    MaximumZ,
    VisibleWaterPercentage,
    VisibleSpacePercentage,
}

/// The arrays of the visible frame and the fixed tables, allocated once.
struct Arrays {
    color_table: [[f32; 3]; 256],
    water_color: [f32; 3],
    /// front, back, left, right
    planes: [Ge3DPlane; 4],
    terrain_polygons: [EeGeTmPolygon; TERRAIN_POLYGONS],
    terrain_vertices: [[EeGeTmRenderVertex; SIDE]; SIDE],
    water_polygons: [EeGeTmPolygon; WATER_POLYGONS],
    water_vertices: [[EeGeTmRenderVertex; SIDE]; SIDE],
    water_texture_indices: [[u32; WATER_GRID]; WATER_GRID],
    terrain_visible: [[u8; SIDE]; SIDE],
    water_visible: [[u8; SIDE]; SIDE],
}

/// A material of the frame (`GETMMaterial`): its texture and polygon lists.
#[derive(Clone, Debug, Default)]
struct Material {
    texture: usize,
    polygons: Vec<*mut EeGeTmPolygon>,
    indices: Vec<*mut EeGeTmPolygon>,
    strips: Vec<*mut EeGeTmPolygon>,
}

impl Material {
    fn of(texture: usize) -> Self {
        Material { texture, ..Default::default() }
    }
}

/// The terrain mesh.
pub struct EeGeTerrainMesh {
    host: EeGeTmHostFn,
    /// The C++ terrain mesh (`this`).
    owner: usize,
    a: Box<Arrays>,
    /// `mPointRows` (each row owns its points).
    point_rows: Vec<GeTmRow<GeTmPoint>>,
    /// `mTileRows` (each row owns its tiles).
    tile_rows: Vec<GeTmRow<GeTmTile>>,
    /// `mTerrainMaterialMap` (texture -> first list index; `std::map` order is the address order) and the list.
    terrain_map: BTreeMap<usize, u32>,
    terrain_materials: Vec<Material>,
    /// `mWaterAnimationMaterialList`'s textures (one per water frame) and `mWaterMaterialList`. The original's
    /// `mWaterMaterialMap` was never filled (only cleared and walked): it is gone.
    water_animation: Vec<usize>,
    water_materials: Vec<Material>,
    /// `mVisibleTileRows`: (y, first x, last x).
    visible_rows: Vec<[i32; 3]>,
    texture_sets: Vec<usize>,
    color_sets: Vec<Vec<u32>>,
    /// The skirt (`mEdge...`) and cliff vertices of the frame, each a heap vertex as the original's `new`.
    #[allow(clippy::vec_box)]
    edge_vertices: Vec<Box<EeGeTmRenderVertex>>,
    edge_points: Vec<Ge3DPoint>,
    #[allow(clippy::vec_box)]
    cliff_vertices: Vec<Box<EeGeTmRenderVertex>>,
    cliff_points: Vec<Ge3DPoint>,
    space_cliff_textures: Vec<usize>,
    fractal: usize,
    space_tile_count: u32,
    water_texture_scale: f32,
    visible_water_percentage: f32,
    visible_space_percentage: f32,
    minimum_z: f32,
    maximum_z: f32,
    playable_width: i32,
    playable_height: i32,
    /// left, top, right, bottom: x + y, y - x, x + y, x - y on each edge
    edges: [i32; 4],
    visible_tile_width: u32,
    visible_tile_height: u32,
    visible_bottom_left_x: u32,
    visible_bottom_left_y: u32,
    water_animation_frame: u32,
    global_water_set_id: u32,
    water_color_set_id: u32,
    water_animation_period: u32,
    visible_poly_count: u32,
    num_visible_tiles: u32,
    fractal_seed: u32,
}

/// `sWaterLastTime`: the last water step's time, shared by every mesh as the original's file static.
static WATER_LAST_TIME: AtomicU64 = AtomicU64::new(0);

/// A fresh render vertex as `GETMRenderVertex()` leaves it (the point at the origin, the colour white; the rest
/// zero where the original left it unset).
const FRESH_VERTEX: EeGeTmRenderVertex = EeGeTmRenderVertex {
    point: Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
    color: WHITE,
    visibility: 0.0,
    fog: 0.0,
    clip_flags: 0,
    linked_visibility: std::ptr::null_mut(),
};

/// # Safety
/// `p` is a live object from `ee_ge_tm_new`.
unsafe fn tm<'a>(p: *mut EeGeTerrainMesh) -> &'a mut EeGeTerrainMesh {
    // SAFETY: the caller's contract; the reference is not held across a host call
    unsafe { &mut *p }
}

/// The arrays, zeroed then set as the original's member constructors left them.
fn new_arrays() -> Box<Arrays> {
    let layout = std::alloc::Layout::new::<Arrays>();
    // SAFETY: the layout is not zero-sized; every field of `Arrays` is valid when zeroed (floats, integers, null
    // pointers), and the box takes the allocation with the same layout
    let mut a = unsafe {
        let raw = std::alloc::alloc_zeroed(layout) as *mut Arrays;
        if raw.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        Box::from_raw(raw)
    };
    a.color_table = [WHITE; 256];
    a.water_color = WHITE;
    for plane in a.planes.iter_mut() {
        plane.normal.z = 1.0;
    }
    for row in a.terrain_vertices.iter_mut().chain(a.water_vertices.iter_mut()) {
        for v in row.iter_mut() {
            v.color = WHITE;
        }
    }
    a
}

impl EeGeTerrainMesh {
    /// A host call made by mesh `p`.
    ///
    /// # Safety
    /// `p` is live; the operation's arguments are as `EeGeTmOp` describes.
    unsafe fn op(p: *mut Self, op: EeGeTmOp, obj: usize, a: isize, b: isize) -> isize {
        // SAFETY: the caller's contract
        if let Some(r) = unsafe { direct_op(op, obj, a, b) } {
            return r;
        }
        // SAFETY: the caller's contract (host and owner are copied out before the call)
        let (host, owner) = unsafe { (tm(p).host, tm(p).owner) };
        // SAFETY: the host's contract
        unsafe { host(owner as *mut c_void, op, obj as *mut c_void, a, b) }
    }

    /// The view the queries read: the rows and the four planes.
    fn view(&self) -> GeTerrainView<'_> {
        GeTerrainView { point_rows: &self.point_rows, tile_rows: &self.tile_rows, planes: &self.a.planes }
    }

    /// The point at map (x, y).
    pub(crate) fn point_ref(&self, x: u32, y: u32) -> &GeTmPoint {
        let row = &self.point_rows[y as usize];
        &row.items[x.wrapping_sub(row.start) as usize]
    }

    /// Mutable access to the point at map (x, y).
    fn point_mut(&mut self, x: u32, y: u32) -> &mut GeTmPoint {
        let row = &mut self.point_rows[y as usize];
        &mut row.items[x.wrapping_sub(row.start) as usize]
    }

    /// The tile at map (x, y).
    fn tile_ref(&self, x: u32, y: u32) -> &GeTmTile {
        let row = &self.tile_rows[y as usize];
        &row.items[x.wrapping_sub(row.start) as usize]
    }

    /// Mutable access to the tile at map (x, y).
    fn tile_mut(&mut self, x: u32, y: u32) -> &mut GeTmTile {
        let row = &mut self.tile_rows[y as usize];
        &mut row.items[x.wrapping_sub(row.start) as usize]
    }

    pub(crate) fn is_valid_point(&self, x: u32, y: u32) -> bool {
        match self.point_rows.get(y as usize) {
            Some(row) => x.wrapping_sub(row.start) < row.count,
            None => false,
        }
    }

    pub(crate) fn is_valid_tile(&self, x: u32, y: u32) -> bool {
        match self.tile_rows.get(y as usize) {
            Some(row) => x.wrapping_sub(row.start) < row.count,
            None => false,
        }
    }

    /// Safe `Intersects(line)`: returns hit distance if the line intersects the terrain.
    pub(crate) fn intersects_line(&self, line: &Ge3DLine) -> Option<f32> {
        let (hit, d) = self.view().intersects(line);
        hit.then_some(d).flatten()
    }

    /// `GETerrainMesh()`: an empty mesh with the default water animation (period 80) and a 64 x 64 colour fractal
    /// seeded from the clock.
    ///
    /// # Safety
    /// `host` serves `owner` from now on.
    pub unsafe fn create(host: EeGeTmHostFn, owner: usize) -> *mut Self {
        let p = Box::into_raw(Box::new(Self {
            host,
            owner,
            a: new_arrays(),
            point_rows: Vec::new(),
            tile_rows: Vec::new(),
            terrain_map: BTreeMap::new(),
            terrain_materials: Vec::new(),
            water_animation: Vec::new(),
            water_materials: Vec::new(),
            visible_rows: Vec::new(),
            texture_sets: Vec::new(),
            color_sets: Vec::new(),
            edge_vertices: Vec::new(),
            edge_points: Vec::new(),
            cliff_vertices: Vec::new(),
            cliff_points: Vec::new(),
            space_cliff_textures: Vec::new(),
            fractal: 0,
            space_tile_count: 0,
            water_texture_scale: -0.71428573,
            visible_water_percentage: 0.0,
            visible_space_percentage: 0.0,
            minimum_z: f32::MAX,
            maximum_z: -f32::MAX,
            playable_width: 0,
            playable_height: 0,
            edges: [0; 4],
            visible_tile_width: 0,
            visible_tile_height: 0,
            visible_bottom_left_x: 0,
            visible_bottom_left_y: 0,
            water_animation_frame: 0,
            global_water_set_id: 0,
            water_color_set_id: 0,
            water_animation_period: 80,
            visible_poly_count: 0,
            num_visible_tiles: 0,
            fractal_seed: 0,
        }));
        // SAFETY: `p` is live; each host call is a statement of its own
        unsafe {
            // TEST ONLY: a fixed colour fractal under the simulation capture (EE_SIM_CAPTURE: the app lane's MAPC and MMPX)
            let seed = if std::env::var_os("EE_SIM_CAPTURE").is_some() {
                1
            } else {
                Self::op(p, EeGeTmOp::Time, 0, 0, 0) as u32
            };
            tm(p).fractal_seed = seed;
            let fractal = Self::op(p, EeGeTmOp::FractalNew, 0, seed as isize, 0) as usize;
            tm(p).fractal = fractal;
        }
        p
    }

    /// `~GETerrainMesh`: the texture sets deleted, the skirt and cliff vertices, the rows and the fractal freed,
    /// then every texture of the terrain materials released; the object freed.
    ///
    /// # Safety
    /// `p` is live; it is freed.
    pub unsafe fn destroy(p: *mut Self) {
        let mut i = 0;
        while i < tm(p).texture_sets.len() {
            let set = tm(p).texture_sets[i];
            Self::op(p, EeGeTmOp::SetDelete, set, 0, 0);
            i += 1;
        }
        tm(p).edge_vertices.clear();
        tm(p).cliff_vertices.clear();
        let fractal = tm(p).fractal;
        Self::op(p, EeGeTmOp::FractalDelete, fractal, 0, 0);
        Self::release_terrain_textures(p);
        drop(Box::from_raw(p));
    }

    /// Every texture of the terrain material map released, in the map's order (the water map was always empty).
    ///
    /// # Safety
    /// `p` is live.
    unsafe fn release_terrain_textures(p: *mut Self) {
        let mut next = tm(p).terrain_map.keys().next().copied();
        while let Some(texture) = next {
            if texture != 0 {
                Self::op(p, EeGeTmOp::TexDereference, texture, 0, 0);
            }
            next = tm(p).terrain_map.range(texture + 1..).next().map(|(k, _)| *k);
            if texture == usize::MAX {
                break;
            }
        }
    }

    /// `ComputeShorelines(x, y)`: the tile's shoreline bits from its eight neighbours.
    pub fn compute_shorelines(&mut self, x: u32, y: u32) {
        let view = self.view();
        if let Some(bits) = view.shoreline(self.space_tile_count > 0, x, y) {
            self.set_water_info(x, y, bits);
        }
    }

    /// `SetWaterInfo(x, y, info)`: the space bit kept.
    pub fn set_water_info(&mut self, x: u32, y: u32, info: u8) {
        let t = self.tile_mut(x, y);
        t.water_info = (t.water_info & SPACE) | info;
    }

    /// `ComputeVertexNormal(x, y)`: the point's normal from its neighbours' heights, quantized by the host.
    ///
    /// # Safety
    /// `p` is live and the point exists.
    pub unsafe fn compute_vertex_normal(p: *mut Self, x: u32, y: u32) {
        let normal = terrain_mesh::vertex_normal(&tm(p).point_rows, x, y);
        let q = Self::op(p, EeGeTmOp::Quantize, 0, &normal as *const GeVector as isize, 0) as *const GeVector;
        tm(p).point_mut(x, y).normal = q;
    }

    /// `CreateFlatMesh(width, height)`: a flat diamond of tiles, every height 0 and every normal straight up.
    ///
    /// # Safety
    /// `p` is live; the size makes at least one tile row.
    pub unsafe fn create_flat_mesh(p: *mut Self, width: i32, height: i32) {
        let up = GeVector { x: 0.0, y: 0.0, z: 1.0 };
        let normal = Self::op(p, EeGeTmOp::Quantize, 0, &up as *const GeVector as isize, 0) as *const GeVector;
        let m = tm(p);
        m.space_tile_count = 0;
        m.playable_width = width;
        m.playable_height = height;
        let layout = terrain_mesh::flat_mesh(width, height);
        m.edges = [layout.left_edge, layout.top_edge, layout.right_edge, layout.bottom_edge];
        m.tile_rows = layout
            .tile_rows
            .iter()
            .map(|&(start, end)| {
                GeTmRow::new(start, vec![GeTmTile::default(); end.wrapping_sub(start).wrapping_add(1) as usize])
            })
            .collect();
        let fresh = GeTmPoint { z: 0.0, normal, color_table_index: 0 };
        m.point_rows = layout
            .point_rows
            .iter()
            .map(|&(start, end)| GeTmRow::new(start, vec![fresh; end.wrapping_sub(start).wrapping_add(1) as usize]))
            .collect();
        m.a.planes = edge_planes(&m.tile_rows);
        m.minimum_z = 0.0;
        m.maximum_z = 0.0;
    }

    /// `SetZ(x, y, z)`: the height, widening the height range (`min`/`max` as the macros compare).
    pub fn set_z(&mut self, x: u32, y: u32, z: f32) {
        self.point_mut(x, y).z = z;
        self.minimum_z = if self.minimum_z < z { self.minimum_z } else { z };
        self.maximum_z = if self.maximum_z > z { self.maximum_z } else { z };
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
        let info = self.tile_ref(x, y).water_info;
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

    /// `SetColorSet(x, y, id)`: the point's colour from colour set `id`, picked by the fractal at the point.
    ///
    /// # Safety
    /// `p` is live; the point and the set exist.
    pub unsafe fn set_color_set(p: *mut Self, x: u32, y: u32, id: u32) {
        let count = tm(p).color_sets[id as usize].len() as u32;
        let fractal = tm(p).fractal;
        let mut value = 0.0f32;
        let xy = (((x & 63) << 16) | (y & 63)) as isize;
        Self::op(p, EeGeTmOp::FractalValue, fractal, &mut value as *mut f32 as isize, xy);
        let index = lrintf(value * (count as f32 - 1.0));
        let m = tm(p);
        let color = m.color_sets[id as usize].get(index as usize).copied().unwrap_or(0);
        m.point_mut(x, y).color_table_index = color as u8;
    }

    /// `SetWaterColorSet(x, y)`: the point's colour from the water colour set by its scaled depth.
    pub fn set_water_color_set(&mut self, x: u32, y: u32) {
        let z = self.point_ref(x, y).z;
        let set = &self.color_sets[self.water_color_set_id as usize];
        let index = terrain_mesh::water_color_index(self.water_texture_scale, z, set.len() as u32);
        let color = set.get(index as usize).copied().unwrap_or(0) as u8;
        self.point_mut(x, y).color_table_index = color;
    }

    /// `SetColorTable(colors)`: up to 256 colours, the rest white.
    pub fn set_color_table(&mut self, colors: &[[f32; 3]]) {
        for (i, slot) in self.a.color_table.iter_mut().enumerate() {
            *slot = colors.get(i).copied().unwrap_or(WHITE);
        }
    }

    /// `SetGlobalWaterState(set, colors, period, scale)`: the water's texture set (its textures the animation
    /// frames), colour set, period and scale; the 33 x 33 texture grid; every underwater point recoloured.
    ///
    /// # Safety
    /// `p` is live; the texture set and colour set exist.
    pub unsafe fn set_global_water_state(p: *mut Self, set_id: u32, color_id: u32, period: u32, scale: f32) {
        let m = tm(p);
        m.global_water_set_id = set_id;
        m.water_color_set_id = color_id;
        m.water_texture_scale = 1.0 / scale;
        m.water_animation_period = period;
        let set = m.texture_sets[set_id as usize];
        let width = Self::op(p, EeGeTmOp::SetWidth, set, 0, 0) as u32;
        let height = Self::op(p, EeGeTmOp::SetHeight, set, 0, 0) as u32;
        tm(p).water_animation.clear();
        for i in 0..width {
            for j in 0..height {
                let texture = Self::op(p, EeGeTmOp::SetTexture, set, i as isize, j as isize) as usize;
                tm(p).water_animation.push(texture);
            }
        }
        let m = tm(p);
        let grid = terrain_mesh::water_texture_indices(height.wrapping_mul(width) as i32);
        for (dst, src) in m.a.water_texture_indices.iter_mut().zip(grid.iter()) {
            dst.copy_from_slice(src);
        }
        for j in 0..m.point_rows.len() {
            let (start, count) = (m.point_rows[j].start, m.point_rows[j].count);
            for i in 0..count {
                if m.point_rows[j].items[i as usize].z < 0.0 {
                    m.set_water_color_set(start.wrapping_add(i), j as u32);
                }
            }
        }
    }

    /// `UpdateFogOfWar(all)`: each visible point's visibility and the visible water and space shares.
    pub fn update_fog_of_war(&mut self, all_visible: bool) {
        let fog = GeTerrainFog {
            visible_row_count: self.visible_rows.len(),
            bottom_left_x: self.visible_bottom_left_x,
            bottom_left_y: self.visible_bottom_left_y,
            tile_width: self.visible_tile_width,
            tile_height: self.visible_tile_height,
            num_visible_tiles: self.num_visible_tiles,
            all_visible,
        };
        let view = GeTerrainView { point_rows: &self.point_rows, tile_rows: &self.tile_rows, planes: &self.a.planes };
        let terrain_vis = &self.a.terrain_visible;
        let water_vis = &self.a.water_visible;
        let terrain_verts = &mut self.a.terrain_vertices;
        let water_verts = &mut self.a.water_vertices;
        if let Some((water, space)) = terrain_mesh::fog_of_war(
            &view,
            &fog,
            |i, j| terrain_vis[i][j] != 0,
            |i, j| water_vis[i][j] != 0,
            |i, j, v| terrain_verts[i][j].visibility = v,
            |i, j, v| water_verts[i][j].visibility = v,
        ) {
            self.visible_water_percentage = water;
            self.visible_space_percentage = space;
        }
    }

    /// `UpdateWaterAnimation()`: the whole periods elapsed since the last step advance the water frame, and every
    /// water material shows its new frame.
    ///
    /// # Safety
    /// `p` is live; with water frames, the water texture set exists.
    pub unsafe fn update_water_animation(p: *mut Self) {
        let frames = tm(p).water_animation.len() as u32;
        let set = tm(p).texture_sets.get(tm(p).global_water_set_id as usize).copied().unwrap_or(0);
        let now = Self::op(p, EeGeTmOp::Time, 0, 0, 0) as u32;
        let last = WATER_LAST_TIME.load(Ordering::Relaxed) as u32;
        let m = tm(p);
        let Some((frame, new_last)) =
            terrain_mesh::water_animation_step(now, last, m.water_animation_period, m.water_animation_frame, frames)
        else {
            return;
        };
        m.water_animation_frame = frame;
        WATER_LAST_TIME.store(new_last as u64, Ordering::Relaxed);
        for i in 0..frames {
            let index = (frame.wrapping_add(i) % frames) as isize;
            let texture = Self::op(p, EeGeTmOp::SetTexture, set, index, 1) as usize;
            let m = tm(p);
            if let Some(material) = m.water_materials.get_mut(i as usize) {
                material.texture = texture;
            }
            m.water_animation[i as usize] = texture;
        }
    }

    /// `UpdateVisibleTerrain(camera, viewport, ...)`: the frame planned for the viewport (`terrain_visible.rs`), the
    /// last frame's materials released, the material lists rebuilt from the plan's textures (each referenced), the
    /// skirt and cliff vertices made and the polygon arrays filled from the plan's vertex references.
    ///
    /// # Safety
    /// `p` is live and has rows; `viewport` is valid.
    pub unsafe fn update_visible_terrain(p: *mut Self, viewport: *const GeViewport, orthographic: bool) {
        let set_count = tm(p).texture_sets.len();
        let mut set_meta: Vec<(u32, u32, u32)> = vec![(0, 0, 0); set_count];
        let mut set_textures: Vec<Vec<usize>> = vec![Vec::new(); set_count];
        for i in 0..set_count {
            // an unregistered id's slot is NULL: an empty view
            let set = tm(p).texture_sets[i];
            if set == 0 {
                continue;
            }
            let width = Self::op(p, EeGeTmOp::SetWidth, set, 0, 0) as u32;
            let height = Self::op(p, EeGeTmOp::SetHeight, set, 0, 0) as u32;
            let n = width.wrapping_mul(height);
            set_textures[i] = vec![0; n as usize];
            for j in 0..n {
                let (a, b) = ((j / height) as isize, (j % height) as isize);
                set_textures[i][j as usize] = Self::op(p, EeGeTmOp::SetTextureAt, set, a, b) as usize;
            }
            let coverage = Self::op(p, EeGeTmOp::SetCoverage, set, 0, 0) as u32;
            set_meta[i] = (width, height, coverage);
        }
        let sets: Vec<GeTextureSetView<'_>> = set_textures
            .iter()
            .zip(&set_meta)
            .map(|(tex, &(width, height, coverage))| GeTextureSetView { textures: tex, width, height, coverage })
            .collect();
        let m = tm(p);
        let input = GeVisibleInput {
            view: m.view(),
            left_edge: m.edges[0],
            top_edge: m.edges[1],
            right_edge: m.edges[2],
            bottom_edge: m.edges[3],
            space_tile_count: m.space_tile_count,
            texture_sets: &sets,
            space_cliff_textures: &m.space_cliff_textures,
            water_texture_indices: m.a.water_texture_indices.as_flattened(),
            side: SIDE as u32,
        };
        let plan = terrain_visible::update_visible_terrain(&input, &*viewport, orthographic);
        m.a.terrain_visible.as_flattened_mut().copy_from_slice(&plan.terrain_visible[..SIDE * SIDE]);
        m.a.water_visible.as_flattened_mut().copy_from_slice(&plan.water_visible[..SIDE * SIDE]);
        m.visible_poly_count = plan.visible_poly_count;
        m.num_visible_tiles = plan.num_visible_tiles;
        m.visible_rows = plan.rows.as_chunks::<3>().0.to_vec();
        m.visible_bottom_left_x = plan.bottom_left_x;
        m.visible_bottom_left_y = plan.bottom_left_y;
        m.visible_tile_width = plan.tile_width;
        m.visible_tile_height = plan.tile_height;
        // the last frame's materials released, the lists rebuilt (the water list from the animation frames)
        Self::release_terrain_textures(p);
        let m = tm(p);
        m.terrain_map.clear();
        m.terrain_materials.clear();
        m.water_materials = m.water_animation.iter().map(|&t| Material::of(t)).collect();
        m.edge_points.clear();
        m.edge_vertices.clear();
        m.cliff_points.clear();
        m.cliff_vertices.clear();
        // the terrain materials: the plan's textures in order (the map keeps a repeated texture's first index),
        // each referenced once per entry
        for (k, &texture) in plan.materials.iter().enumerate() {
            let m = tm(p);
            m.terrain_map.entry(texture).or_insert(k as u32);
            m.terrain_materials.push(Material::of(texture));
            if texture != 0 {
                Self::op(p, EeGeTmOp::TexReference, texture, 0, 0);
            }
        }
        // the skirt vertices (black, fully visible) and the cliff vertices (following a terrain vertex's
        // visibility)
        let m = tm(p);
        for point in plan.edge_points.iter() {
            m.edge_points.push(*point);
            let v = EeGeTmRenderVertex { color: [0.0; 3], visibility: 1.0, clip_flags: ALL_CLIPPED, ..FRESH_VERTEX };
            m.edge_vertices.push(Box::new(v));
        }
        for (k, point) in plan.cliff_points.iter().enumerate() {
            m.cliff_points.push(*point);
            let (a, b) = (plan.cliff_links[2 * k] as usize, plan.cliff_links[2 * k + 1] as usize);
            let v = EeGeTmRenderVertex {
                visibility: -1.0,
                linked_visibility: &mut m.a.terrain_vertices[a][b].visibility,
                clip_flags: ALL_CLIPPED,
                ..FRESH_VERTEX
            };
            m.cliff_vertices.push(Box::new(v));
        }
        // the polygons, into the arrays and their materials' lists (a frame past an array's capacity stops
        // there)
        for (k, planned) in plan.terrain_polygons.iter().take(TERRAIN_POLYGONS).enumerate() {
            let polygon = m.fill_polygon(planned, false, k);
            if let Some(material) = m.terrain_materials.get_mut(planned.material as usize) {
                material.polygons.push(polygon);
            }
        }
        for (k, planned) in plan.water_polygons.iter().take(WATER_POLYGONS).enumerate() {
            let polygon = m.fill_polygon(planned, true, k);
            if let Some(material) = m.water_materials.get_mut(planned.material as usize) {
                material.polygons.push(polygon);
            }
        }
        for material in m.terrain_materials.iter_mut().chain(m.water_materials.iter_mut()) {
            let n = material.polygons.len() + 2;
            material.strips.resize(n, std::ptr::null_mut());
            material.indices.resize(n, std::ptr::null_mut());
        }
    }

    /// A planned polygon into a polygon of the arrays: its corners as pointers, its alphas, and its texture
    /// coordinates when the plan set them (a skirt polygon keeps its slot's, as the original did).
    fn fill_polygon(&mut self, planned: &GeVisiblePolygon, water: bool, k: usize) -> *mut EeGeTmPolygon {
        let mut vertices: [*mut EeGeTmRenderVertex; 3] = [std::ptr::null_mut(); 3];
        for (v, slot) in vertices.iter_mut().enumerate() {
            let r = planned.vertices[v];
            *slot = match r.kind {
                0 => &mut self.a.terrain_vertices[r.a as usize][r.b as usize],
                1 => &mut self.a.water_vertices[r.a as usize][r.b as usize],
                2 => self.edge_vertices[r.a as usize].as_mut(),
                _ => self.cliff_vertices[r.a as usize].as_mut(),
            };
        }
        let out = if water { &mut self.a.water_polygons[k] } else { &mut self.a.terrain_polygons[k] };
        for v in 0..3 {
            out.vertices[v] = vertices[v];
            out.alpha[v] = planned.alpha[v];
            if planned.uv_set != 0 {
                out.uv[v] = planned.uv[v];
            }
        }
        out
    }

    /// `Load(major, minor, file)`: the map size (then a flat mesh of it), each tile's texture set (an unregistered
    /// id becomes 0) and water info, each point's height and colour, the fractal seed (the fractal recomputed from
    /// it), then every normal; returns the first read error.
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn load(p: *mut Self, io: &mut impl FieldIo) -> i32 {
        let m = tm(p);
        let result = terrain_mesh::load_size(io, &mut m.playable_width, &mut m.playable_height);
        if result != 0 {
            return result;
        }
        let (w, h) = (m.playable_width, m.playable_height);
        Self::create_flat_mesh(p, w, h);
        let m = tm(p);
        let mut valid = [0u8; 256];
        for (i, v) in valid.iter_mut().enumerate() {
            *v = u8::from(m.texture_sets.get(i).is_some_and(|&s| s != 0));
        }
        let mut state = GeTerrainLoad {
            space_tile_count: m.space_tile_count,
            minimum_z: m.minimum_z,
            maximum_z: m.maximum_z,
            fractal_seed: m.fractal_seed,
            compute_fractal: false,
        };
        let result = terrain_mesh::load_body(io, &mut m.tile_rows, &mut m.point_rows, &valid, &mut state);
        m.space_tile_count = state.space_tile_count;
        m.minimum_z = state.minimum_z;
        m.maximum_z = state.maximum_z;
        m.fractal_seed = state.fractal_seed;
        if state.compute_fractal {
            let (fractal, seed) = (m.fractal, m.fractal_seed);
            Self::op(p, EeGeTmOp::FractalCompute, fractal, seed as isize, 0);
        }
        let mut j = 0;
        while j < tm(p).point_rows.len() {
            let (start, count) = (tm(p).point_rows[j].start, tm(p).point_rows[j].count);
            for i in 0..count {
                Self::compute_vertex_normal(p, start.wrapping_add(i), j as u32);
            }
            j += 1;
        }
        result
    }

    /// `Save(file)`: the map size, the tiles, the points and the fractal seed; returns the first write error.
    pub fn save(&self, io: &mut impl FieldIo) -> i32 {
        let view = self.view();
        terrain_mesh::save(io, &view, self.playable_width, self.playable_height, self.fractal_seed)
    }

    fn materials(&mut self, water: bool) -> &mut Vec<Material> {
        if water {
            &mut self.water_materials
        } else {
            &mut self.terrain_materials
        }
    }
}

// ---- the C++ class's forwarders ----

/// `GETerrainMesh()`.
///
/// # Safety
/// `host` serves `owner` (the C++ mesh) for the object's life.
pub unsafe fn ee_ge_tm_new(host: EeGeTmHostFn, owner: *mut c_void) -> *mut EeGeTerrainMesh {
    EeGeTerrainMesh::create(host, owner as usize)
}

/// A scalar of the mesh (`unsigned long` values; 0 for the float ones).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_get(p: *const EeGeTerrainMesh, what: EeGeTmVal) -> u32 {
    let m = &*p;
    match what {
        EeGeTmVal::GlobalWaterSetId => m.global_water_set_id,
        EeGeTmVal::NumVisibleTiles => m.num_visible_tiles,
        EeGeTmVal::VisibleTileRows => m.visible_rows.len() as u32,
        EeGeTmVal::VisiblePolyCount => m.visible_poly_count,
        EeGeTmVal::TerrainMaterialCount => m.terrain_materials.len() as u32,
        EeGeTmVal::WaterMaterialCount => m.water_materials.len() as u32,
        EeGeTmVal::SpaceCliffTextureCount => m.space_cliff_textures.len() as u32,
        EeGeTmVal::EdgeVertexCount => m.edge_points.len() as u32,
        EeGeTmVal::CliffVertexCount => m.cliff_points.len() as u32,
        EeGeTmVal::BottomLeftX => m.visible_bottom_left_x,
        EeGeTmVal::BottomLeftY => m.visible_bottom_left_y,
        EeGeTmVal::VisibleTileWidth => m.visible_tile_width,
        EeGeTmVal::VisibleTileHeight => m.visible_tile_height,
        EeGeTmVal::TileRowCount => m.tile_rows.len() as u32,
        EeGeTmVal::SpaceTileCount => m.space_tile_count,
        _ => 0,
    }
}

/// A float of the mesh (0 for the `unsigned long` ones).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_get_f(p: *const EeGeTerrainMesh, what: EeGeTmVal) -> f32 {
    let m = &*p;
    match what {
        EeGeTmVal::MinimumZ => m.minimum_z,
        EeGeTmVal::MaximumZ => m.maximum_z,
        EeGeTmVal::VisibleWaterPercentage => m.visible_water_percentage,
        EeGeTmVal::VisibleSpacePercentage => m.visible_space_percentage,
        _ => 0.0,
    }
}

/// `SetVisibleWaterTilePercentage`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_set_water_percentage(p: *mut EeGeTerrainMesh, percentage: f32) {
    (*p).visible_water_percentage = percentage;
}

/// Map-edge plane `which` (front, back, left, right).
///
/// # Safety
/// `p` is live; `which` < 4.
pub unsafe fn ee_ge_tm_plane(p: *const EeGeTerrainMesh, which: u32) -> *const Ge3DPlane {
    &(*p).a.planes[which as usize]
}

/// `GetIsEdgeTile` (`which` 0), `GetIsLeftEdgeTile` (1), `GetIsTopEdgeTile` (2), `GetIsRightEdgeTile` (3),
/// `GetIsBottomEdgeTile` (4).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_is_edge_tile(p: *const EeGeTerrainMesh, x: i32, y: i32, which: u32) -> bool {
    let e = &(*p).edges;
    let left = x.wrapping_add(y) == e[0];
    let top = y.wrapping_sub(x) == e[1];
    let right = x.wrapping_add(y) == e[2];
    let bottom = x.wrapping_sub(y) == e[3];
    match which {
        0 => left || top || right || bottom,
        1 => left,
        2 => top,
        3 => right,
        _ => bottom,
    }
}

/// `GetIsValidPoint` (`tile` false) or `GetIsValidTile` (true).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_is_valid(p: *const EeGeTerrainMesh, x: u32, y: u32, tile: bool) -> bool {
    let m = &*p;
    if tile {
        m.is_valid_tile(x, y)
    } else {
        m.is_valid_point(x, y)
    }
}

/// The point at map (x, y) (`GetZ`, `GetColorTableIndex`, `GetVertexNormal` read it).
///
/// # Safety
/// `p` is live and the point exists.
pub unsafe fn ee_ge_tm_point(p: *const EeGeTerrainMesh, x: u32, y: u32) -> *const GeTmPoint {
    (*p).point_ref(x, y)
}

/// `GetVertexColor(x, y)`: the colour table's entry of the point's index.
///
/// # Safety
/// `p` is live and the point exists.
pub unsafe fn ee_ge_tm_vertex_color(p: *const EeGeTerrainMesh, x: u32, y: u32) -> *const f32 {
    let m = &*p;
    let index = m.point_ref(x, y).color_table_index;
    m.a.color_table[index as usize].as_ptr()
}

/// `GetWaterColor`: the water colour (white: nothing sets it).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_water_color(p: *const EeGeTerrainMesh) -> *const f32 {
    (&*p).a.water_color.as_ptr()
}

/// The tile at map (x, y) (`GetTextureSetID`, `GetWaterInfo`, `GetIsWaterTile` read it).
///
/// # Safety
/// `p` is live and the tile exists.
pub unsafe fn ee_ge_tm_tile(p: *const EeGeTerrainMesh, x: u32, y: u32) -> *const GeTmTile {
    (*p).tile_ref(x, y)
}

/// The tile edits of the header: `ReferenceTile` (`what` 0), `DereferenceTile` (1), `SetTileReferenceCount` (2,
/// `value`), `SetTextureSet` (3, `value`), `SetWaterInfo` (4, `value`), `SetIsWater` (5, `value` != 0),
/// `SetIsSpace` (6, `value` != 0), `ComputeShorelines` (7).
///
/// # Safety
/// `p` is live and the tile exists.
pub unsafe fn ee_ge_tm_tile_edit(p: *mut EeGeTerrainMesh, x: u32, y: u32, what: u32, value: u32) {
    let m = &mut *p;
    match what {
        0 => {
            let t = m.tile_mut(x, y);
            t.reference_count = if t.reference_count > 0 { t.reference_count.wrapping_add(1) } else { 2 };
        }
        1 => {
            let t = m.tile_mut(x, y);
            t.reference_count = t.reference_count.wrapping_sub(1);
        }
        2 => m.tile_mut(x, y).reference_count = value as u16,
        3 => m.tile_mut(x, y).texture_set_id = value as u8,
        4 => m.set_water_info(x, y, value as u8),
        5 => m.set_is_water(x, y, value != 0),
        6 => m.set_is_space(x, y, value != 0),
        _ => m.compute_shorelines(x, y),
    }
}

/// `GetIsSpaceTile(x, y)`: false off the map.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_is_space_tile(p: *const EeGeTerrainMesh, x: u32, y: u32) -> bool {
    let m = &*p;
    m.is_valid_tile(x, y) && m.tile_ref(x, y).water_info & SPACE != 0
}

/// The point edits: `SetZ` (`what` 0, `z`), `SetColorFromColorTableIndex` (1, `value`), `SetColorSet` (2, `value`
/// the set), `SetWaterColorSet` (3), `ComputeVertexNormal` (4).
///
/// # Safety
/// `p` is live and the point exists (and for 2 and 3 the colour set).
pub unsafe fn ee_ge_tm_point_edit(p: *mut EeGeTerrainMesh, x: u32, y: u32, what: u32, value: u32, z: f32) {
    match what {
        0 => (*p).set_z(x, y, z),
        1 => (*p).point_mut(x, y).color_table_index = value as u8,
        2 => EeGeTerrainMesh::set_color_set(p, x, y, value),
        3 => (*p).set_water_color_set(x, y),
        _ => EeGeTerrainMesh::compute_vertex_normal(p, x, y),
    }
}

/// `GetMeshZ(x, y)`.
///
/// # Safety
/// `p` is live; the tile under the position exists.
pub unsafe fn ee_ge_tm_mesh_z(p: *const EeGeTerrainMesh, x: f32, y: f32) -> f32 {
    (*p).view().mesh_z(x, y)
}

/// `GetMeshNormal(x, y, out)`.
///
/// # Safety
/// As `ee_ge_tm_mesh_z`; `out` is valid.
pub unsafe fn ee_ge_tm_mesh_normal(p: *const EeGeTerrainMesh, x: f32, y: f32, out: *mut GeVector) {
    *out = (*p).view().mesh_normal(x, y);
}

/// `GetClosestTile(line, x, y)`.
///
/// # Safety
/// `p` is live; the pointers are valid.
pub unsafe fn ee_ge_tm_closest_tile_line(
    p: *const EeGeTerrainMesh,
    line: *const Ge3DLine,
    out_x: *mut i32,
    out_y: *mut i32,
) {
    let line = *line;
    let (x, y) = (*p).view().closest_tile_to_line(&line);
    *out_x = x;
    *out_y = y;
}

/// `GetClosestTile(point, x, y)`.
///
/// # Safety
/// `p` is live; the pointers are valid.
pub unsafe fn ee_ge_tm_closest_tile_point(
    p: *const EeGeTerrainMesh,
    point: *const Ge3DPoint,
    out_x: *mut i32,
    out_y: *mut i32,
) {
    let (x, y) = (*p).view().closest_tile_to_point(*point);
    *out_x = x;
    *out_y = y;
}

/// `Intersects(line, distance)`: `distance` is written whenever the original wrote it.
///
/// # Safety
/// `p` is live; the pointers are valid.
pub unsafe fn ee_ge_tm_intersects(p: *const EeGeTerrainMesh, line: *const Ge3DLine, distance: *mut f32) -> bool {
    let line = *line;
    let (hit, d) = (*p).view().intersects(&line);
    if let Some(d) = d {
        *distance = d;
    }
    hit
}

/// `GetTileRowsInVolume`: the tile rows under the convex hull of `volume` (`count` points) as (y, first x, last x)
/// triples into `out_rows` (room for `3 * TileRowCount`), the bounding box into `bounds`; returns the row count.
///
/// # Safety
/// `p` is live; the pointers are valid for those sizes.
pub unsafe fn ee_ge_tm_rows_in_volume(
    p: *const EeGeTerrainMesh,
    volume: *const Ge3DPoint,
    count: usize,
    out_rows: *mut i32,
    bounds: *mut i32,
) -> usize {
    let m = &*p;
    let points = if volume.is_null() || count == 0 { &[][..] } else { std::slice::from_raw_parts(volume, count) };
    let (rows, min, max) = terrain_volume::tile_rows_in_volume_rows(points, &m.tile_rows);
    for (k, (y, first, last)) in rows.iter().enumerate() {
        *out_rows.add(3 * k) = *y;
        *out_rows.add(3 * k + 1) = *first;
        *out_rows.add(3 * k + 2) = *last;
    }
    *bounds = min.0;
    *bounds.add(1) = min.1;
    *bounds.add(2) = max.0;
    *bounds.add(3) = max.1;
    rows.len()
}

/// `RegisterColorSet(set, id)`: returns the new id.
///
/// # Safety
/// `p` is live; `colors` holds `count` values.
pub unsafe fn ee_ge_tm_register_color_set(p: *mut EeGeTerrainMesh, colors: *const u32, count: usize) -> u32 {
    let m = &mut *p;
    let id = m.color_sets.len() as u32;
    let set = if count == 0 { Vec::new() } else { std::slice::from_raw_parts(colors, count).to_vec() };
    m.color_sets.push(set);
    id
}

/// `RegisterTextureSet(set, id)`: returns the new id (the mesh deletes the set).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_register_texture_set(p: *mut EeGeTerrainMesh, set: *mut c_void) -> u32 {
    let m = &mut *p;
    m.texture_sets.push(set as usize);
    (m.texture_sets.len() - 1) as u32
}

/// `RegisterColorSet(set, outID)` as the C++ returns it: the id into `out`, 0.
///
/// # Safety
/// `p` is live; `colors` holds `count` values; `out` is valid for a write.
pub unsafe fn ee_ge_tm_register_color_set_out(
    p: *mut EeGeTerrainMesh,
    colors: *const u32,
    count: usize,
    out: *mut u32,
) -> i32 {
    *out = ee_ge_tm_register_color_set(p, colors, count);
    0
}

/// `RegisterTextureSet(set, outID)` as the C++ returns it: the id into `out`, 0.
///
/// # Safety
/// `p` is live; `out` is valid for a write.
pub unsafe fn ee_ge_tm_register_texture_set_out(p: *mut EeGeTerrainMesh, set: *mut c_void, out: *mut u32) -> i32 {
    *out = ee_ge_tm_register_texture_set(p, set);
    0
}

/// Two of the mesh's values (`GetTerrainVisibleBottomLeftIndices`, `GetTerrainVisibleTileDimensions`).
///
/// # Safety
/// `p` is live; the outs are valid for a write.
pub unsafe fn ee_ge_tm_get_pair(
    p: *const EeGeTerrainMesh,
    a: EeGeTmVal,
    b: EeGeTmVal,
    out_a: *mut u32,
    out_b: *mut u32,
) {
    *out_a = ee_ge_tm_get(p, a);
    *out_b = ee_ge_tm_get(p, b);
}

/// `GetRegisteredTextureSet(id)` (NULL past the registered ones).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_texture_set(p: *const EeGeTerrainMesh, id: u32) -> *mut c_void {
    (&*p).texture_sets.get(id as usize).copied().unwrap_or(0) as *mut c_void
}

/// `SetColorTable(colors)`: `count` colours of three floats.
///
/// # Safety
/// `p` is live; `colors` holds `count` colours.
pub unsafe fn ee_ge_tm_set_color_table(p: *mut EeGeTerrainMesh, colors: *const [f32; 3], count: usize) {
    let colors = if count == 0 { &[][..] } else { std::slice::from_raw_parts(colors, count) };
    (*p).set_color_table(colors);
}

/// `SetSpaceCliffTextures(textures)`.
///
/// # Safety
/// `p` is live; `textures` holds `count` pointers.
pub unsafe fn ee_ge_tm_set_space_cliff_textures(p: *mut EeGeTerrainMesh, textures: *const *mut c_void, count: usize) {
    (*p).space_cliff_textures = if count == 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(textures, count).iter().map(|&t| t as usize).collect()
    };
}

/// `UpdateFogOfWar(all)`.
///
/// # Safety
/// `p` is live and has rows.
pub unsafe fn ee_ge_tm_update_fog_of_war(p: *mut EeGeTerrainMesh, all_visible: bool) {
    (*p).update_fog_of_war(all_visible)
}

/// `Load(major, minor, file)`.
///
/// # Safety
/// `p` is live; `file` is a live C++ `FSFile*`.
pub unsafe fn ee_ge_tm_load(p: *mut EeGeTerrainMesh, file: *mut c_void) -> i32 {
    EeGeTerrainMesh::load(p, &mut CppFileIo::from_raw(file))
}

/// `Save(file)`.
///
/// # Safety
/// `p` is live; `file` is a live C++ `FSFile*`.
pub unsafe fn ee_ge_tm_save(p: *const EeGeTerrainMesh, file: *mut c_void) -> i32 {
    (*p).save(&mut CppFileIo::from_raw(file))
}

/// The visible tile row `index`: (y, first x, last x) into `out`.
///
/// # Safety
/// `p` is live; the row exists; `out` holds three values.
pub unsafe fn ee_ge_tm_visible_row(p: *const EeGeTerrainMesh, index: u32, out: *mut i32) {
    let rows = &(*p).visible_rows;
    let r = rows[index as usize];
    std::ptr::copy_nonoverlapping(r.as_ptr(), out, 3);
}

/// `GetVisibleTileRow(index, outY, outStartX, outEndX)`: the row's three values.
///
/// # Safety
/// `p` is live, `index` one of its rows; the outs are valid for a write.
pub unsafe fn ee_ge_tm_visible_row_parts(
    p: *const EeGeTerrainMesh,
    index: u32,
    out_y: *mut i32,
    out_start_x: *mut i32,
    out_end_x: *mut i32,
) {
    let r = (&(*p).visible_rows)[index as usize];
    (*out_y, *out_start_x, *out_end_x) = (r[0], r[1], r[2]);
}

/// The render vertex array (`GetTerrainRenderVertexArray`, or with `water` `GetWaterRenderVertexArray`):
/// `[GETM_VISIBLE_POINTS][GETM_VISIBLE_POINTS]`.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_render_vertices(p: *mut EeGeTerrainMesh, water: bool) -> *mut EeGeTmRenderVertex {
    let a = &mut (*p).a;
    if water {
        a.water_vertices.as_mut_ptr().cast()
    } else {
        a.terrain_vertices.as_mut_ptr().cast()
    }
}

/// The visible point flags (`GetTerrainPointVisibilityArray`, or with `water` the water's), as bytes.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_point_visibility(p: *mut EeGeTerrainMesh, water: bool) -> *mut u8 {
    let a = &mut (*p).a;
    if water {
        a.water_visible.as_mut_ptr().cast()
    } else {
        a.terrain_visible.as_mut_ptr().cast()
    }
}

/// `GetMaterialView(water, index, out)`.
///
/// # Safety
/// `p` is live; the material exists; `out` is valid.
pub unsafe fn ee_ge_tm_material(p: *mut EeGeTerrainMesh, water: bool, index: u32, out: *mut EeGeTmMaterialView) {
    let m = &mut (*p).materials(water)[index as usize];
    *out = EeGeTmMaterialView {
        texture: m.texture as *mut c_void,
        polygons: m.polygons.as_mut_ptr(),
        polygon_count: m.polygons.len(),
        indices: m.indices.as_mut_ptr(),
        indices_length: m.indices.len(),
        strips: m.strips.as_mut_ptr(),
        strips_length: m.strips.len(),
    };
}

/// `GetTerrainMaterialMap`: up to `capacity` (texture, index) entries in texture order; returns the entry count.
///
/// # Safety
/// `p` is live; the out arrays hold `capacity` values.
pub unsafe fn ee_ge_tm_material_map(
    p: *const EeGeTerrainMesh,
    textures: *mut *mut c_void,
    indices: *mut u32,
    capacity: usize,
) -> usize {
    let map = &(*p).terrain_map;
    for (k, (&texture, &index)) in map.iter().take(capacity).enumerate() {
        *textures.add(k) = texture as *mut c_void;
        *indices.add(k) = index;
    }
    map.len()
}

/// The skirt vertices (`cliff` false: `GetEdgeRenderVertices`) or the cliff vertices, as pointers.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_edge_vertices(p: *const EeGeTerrainMesh, cliff: bool) -> *const *mut EeGeTmRenderVertex {
    let m = &*p;
    if cliff {
        m.cliff_vertices.as_ptr().cast()
    } else {
        m.edge_vertices.as_ptr().cast()
    }
}

/// The skirt (or cliff) vertices' world points.
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_ge_tm_edge_points(p: *const EeGeTerrainMesh, cliff: bool) -> *const Ge3DPoint {
    let m = &*p;
    if cliff {
        m.cliff_points.as_ptr()
    } else {
        m.edge_points.as_ptr()
    }
}

#[cfg(test)]
#[path = "tmobj_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tmobj_golden.rs"]
mod golden;
