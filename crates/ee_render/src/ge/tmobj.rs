//! `GETerrainMesh`'s drawing half as a Rust object (R4.3, eleventh part; its terrain, the height field the
//! simulation reads, moved to `ee_sim::terrain::TerrainField` in R0): the registered texture sets, the colour table,
//! the water animation, and the visible frame (the render vertex and polygon arrays, the materials, the skirt and cliff vertices, the visible
//! rows and point flags), with every method of GETerrainMesh.cpp and every accessor of its header.
//!
//! Every call the original made on another object (the clock, the texture sets and the textures' references) is one
//! host operation (`EeGeTmOp`, `GETerrainMesh::Host`), in the original's order. A frame reads the map's terrain
//! (`TerrainField`), passed in: the visible plan is `terrain_visible.rs`'s and `terrain_volume.rs`'s, the fog of war
//! `ee_sim::terrain::mesh`'s and the water grid `terrain_water.rs`'s.
//!
//! Reads of a point or a tile go through the row table unchecked, as the header's inlines did (an index off its
//! row is the caller's error, as it was).

// `c_ulong` is `u32` here but `u64` on LP64: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ge::terrain_visible::{self, GeTextureSetView, GeVisibleInput, TextureOrder};
use crate::ge::terrain_water::{self, WATER_GRID};
use crate::ge::viewport::GeViewport;
use ee_sim::terrain::mesh::{self as terrain_mesh, GeTerrainFog};
use ee_sim::terrain::TerrainField;

/// `GETM_VISIBLE_POINTS`: the side of the visible point arrays.
pub const EE_GE_TM_SIDE: usize = 257;
const SIDE: usize = EE_GE_TM_SIDE;
const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

/// The calls a terrain mesh makes on other objects. `obj` is the object called; `a`, `b` as each says.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGeTmOp {
    /// `TMGetTime()`.
    Time = 1,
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
/// instead): the clock (`TMGetTime`: ee_base's), a texture set's reads (`GETextureSet`'s accessors over its Rust
/// set, read in place: `cppobj.rs` plain) and a texture's `Reference()`.
///
/// # Safety
/// The operation's arguments are as `EeGeTmOp` describes.
unsafe fn direct_op(op: EeGeTmOp, obj: usize, a: isize, b: isize) -> Option<isize> {
    if cfg!(test) {
        return None;
    }
    use crate::ge::cppobj;
    use crate::ge::texset::{ee_ge_tset_get, ee_ge_tset_size, EeGeTextureSet};
    let set = || cppobj::plain::<EeGeTextureSet>(obj);
    Some(match op {
        EeGeTmOp::Time => ee_base::time::ee_time_get() as isize,
        EeGeTmOp::SetWidth => ee_ge_tset_size(&*set(), 0) as isize,
        EeGeTmOp::SetHeight => ee_ge_tset_size(&*set(), 1) as isize,
        EeGeTmOp::SetCoverage => ee_ge_tset_size(&*set(), 2) as isize,
        EeGeTmOp::SetTexture => ee_ge_tset_get(&*set(), a as u32, b as u32, true) as isize,
        EeGeTmOp::SetTextureAt => ee_ge_tset_get(&*set(), a as u32, b as u32, false) as isize,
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

/// The host: `owner` is the C++ terrain mesh of the object calling.
pub type EeGeTmHostFn = unsafe fn(owner: *mut c_void, op: EeGeTmOp, obj: *mut c_void, a: isize, b: isize) -> isize;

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
    /// floats
    VisibleWaterPercentage,
    VisibleSpacePercentage,
}

/// The arrays of the visible frame and the fixed tables, allocated once.
struct Arrays {
    color_table: [[f32; 3]; 256],
    water_color: [f32; 3],
    terrain_visibility: [[f32; SIDE]; SIDE],
    water_texture_indices: [[u32; WATER_GRID]; WATER_GRID],
    terrain_visible: [[u8; SIDE]; SIDE],
    water_visible: [[u8; SIDE]; SIDE],
}

/// The terrain mesh.
pub struct EeGeTerrainMesh {
    host: EeGeTmHostFn,
    /// The C++ terrain mesh (`this`).
    owner: usize,
    a: Box<Arrays>,
    /// `mTerrainMaterialMap` (texture -> first list index; `std::map` order is the address order) and the textures.
    terrain_map: BTreeMap<usize, u32>,
    terrain_materials: Vec<usize>,
    /// `mWaterAnimationMaterialList`'s textures (one per water frame) and `mWaterMaterialList` textures.
    water_animation: Vec<usize>,
    water_materials: Vec<usize>,
    /// `mVisibleTileRows`: (y, first x, last x).
    visible_rows: Vec<[i32; 3]>,
    texture_sets: Vec<usize>,
    space_cliff_textures: Vec<usize>,
    visible_water_percentage: f32,
    visible_space_percentage: f32,
    visible_tile_width: u32,
    visible_tile_height: u32,
    visible_bottom_left_x: u32,
    visible_bottom_left_y: u32,
    water_animation_frame: u32,
    global_water_set_id: u32,
    water_animation_period: u32,
    visible_poly_count: u32,
    num_visible_tiles: u32,
    /// TEST ONLY (`EE_SIM_CAPTURE` set, as the colour fractal's seed): the textures ordered by rank, not address
    /// ([`TextureOrder::Ranked`]), so a tile's base layer and the materials' draw order are the same every run.
    pinned_texture_order: bool,
    /// The ranks of the last frame (empty unless pinned).
    texture_ranks: HashMap<usize, u32>,
    /// The last frame's plan (the new renderer's terrain reads it: renderer::terrain).
    plan: terrain_visible::VisiblePlan,
}

/// `sWaterLastTime`: the last water step's time, shared by every mesh as the original's file static (a u32; or
/// [`WATER_RESTART`]).
static WATER_LAST_TIME: AtomicU64 = AtomicU64::new(0);

/// TEST ONLY: `WATER_LAST_TIME` after [`EeGeTerrainMesh::restart_water_animation`]: the next step runs from time 0
/// and frame 0 (no u32 time is this value).
const WATER_RESTART: u64 = u64::MAX;

/// # Safety
/// `p` is a live object from `ee_ge_tm_new`.
unsafe fn tm<'a>(p: *mut EeGeTerrainMesh) -> &'a mut EeGeTerrainMesh {
    &mut *p
}

/// The arrays, zeroed then set as the original's member constructors left them.
fn new_arrays() -> Box<Arrays> {
    let layout = std::alloc::Layout::new::<Arrays>();
    // SAFETY: the layout is not zero-sized; every field of `Arrays` is valid when zeroed (floats and integers),
    // and the box takes the allocation with the same layout
    let mut a = unsafe {
        let raw = std::alloc::alloc_zeroed(layout) as *mut Arrays;
        if raw.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        Box::from_raw(raw)
    };
    a.color_table = [WHITE; 256];
    a.water_color = WHITE;
    a
}

impl EeGeTerrainMesh {
    /// A host call made by mesh `p`.
    ///
    /// # Safety
    /// `p` is live; the operation's arguments are as `EeGeTmOp` describes.
    unsafe fn op(p: *mut Self, op: EeGeTmOp, obj: usize, a: isize, b: isize) -> isize {
        if let Some(r) = direct_op(op, obj, a, b) {
            return r;
        }
        let (host, owner) = (tm(p).host, tm(p).owner);
        host(owner as *mut c_void, op, obj as *mut c_void, a, b)
    }

    /// `GETerrainMesh()`'s drawing half: no frame, the default water animation (period 80).
    ///
    /// # Safety
    /// `host` serves `owner` from now on.
    pub unsafe fn create(host: EeGeTmHostFn, owner: usize) -> *mut Self {
        Box::into_raw(Box::new(Self {
            host,
            owner,
            a: new_arrays(),
            terrain_map: BTreeMap::new(),
            terrain_materials: Vec::new(),
            water_animation: Vec::new(),
            water_materials: Vec::new(),
            visible_rows: Vec::new(),
            texture_sets: Vec::new(),
            space_cliff_textures: Vec::new(),
            visible_water_percentage: 0.0,
            visible_space_percentage: 0.0,
            visible_tile_width: 0,
            visible_tile_height: 0,
            visible_bottom_left_x: 0,
            visible_bottom_left_y: 0,
            water_animation_frame: 0,
            global_water_set_id: 0,
            water_animation_period: 80,
            visible_poly_count: 0,
            num_visible_tiles: 0,
            pinned_texture_order: !cfg!(test) && std::env::var_os("EE_SIM_CAPTURE").is_some(),
            texture_ranks: HashMap::new(),
            plan: terrain_visible::VisiblePlan::default(),
        }))
    }

    /// `~GETerrainMesh`'s first step: the registered texture sets deleted (the mesh owns them).
    ///
    /// # Safety
    /// `p` is live.
    pub unsafe fn delete_texture_sets(p: *mut Self) {
        let sets = std::mem::take(&mut tm(p).texture_sets);
        for set in sets {
            Self::op(p, EeGeTmOp::SetDelete, set, 0, 0);
        }
    }

    /// `~GETerrainMesh`: the texture sets deleted, the skirt and cliff vertices freed, then every texture of the
    /// terrain materials released; the object freed. (The colour fractal the original freed between the two is the
    /// map's terrain's, freed with it.)
    ///
    /// # Safety
    /// `p` is live; it is freed.
    pub unsafe fn destroy(p: *mut Self) {
        Self::delete_texture_sets(p);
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

    /// The registered texture sets as `TerrainField::load` checks a tile's set id: 1 for a registered, non-NULL
    /// set.
    pub fn valid_texture_sets(&self) -> [u8; 256] {
        let mut valid = [0u8; 256];
        for (i, v) in valid.iter_mut().enumerate() {
            *v = u8::from(self.texture_sets.get(i).is_some_and(|&s| s != 0));
        }
        valid
    }

    /// `SetColorTable(colors)`: up to 256 colours, the rest white.
    pub fn set_color_table(&mut self, colors: &[[f32; 3]]) {
        for (i, slot) in self.a.color_table.iter_mut().enumerate() {
            *slot = colors.get(i).copied().unwrap_or(WHITE);
        }
    }

    /// `GetVertexColor(x, y)`: the colour table's entry of the terrain point's index.
    pub fn vertex_color(&self, terrain: &TerrainField, x: u32, y: u32) -> [f32; 3] {
        self.a.color_table[terrain.point(x, y).color_table_index as usize]
    }

    /// `GetWaterColor`: the water colour (white: nothing sets it).
    pub fn water_color(&self) -> [f32; 3] {
        self.a.water_color
    }

    /// `SetGlobalWaterState(set, colors, period, scale)`: the water's texture set (its textures the animation
    /// frames) and period, the 33 x 33 texture grid; the terrain's water colours (every underwater point
    /// recoloured).
    ///
    /// # Safety
    /// `p` is live; the texture set and colour set exist.
    pub unsafe fn set_global_water_state(
        p: *mut Self,
        terrain: &mut TerrainField,
        set_id: u32,
        color_id: u32,
        period: u32,
        scale: f32,
    ) {
        let m = tm(p);
        m.global_water_set_id = set_id;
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
        let grid = terrain_water::water_texture_indices(height.wrapping_mul(width) as i32);
        for (dst, src) in m.a.water_texture_indices.iter_mut().zip(grid.iter()) {
            dst.copy_from_slice(src);
        }
        terrain.set_water_colors(ee_sim::terrain::ColorSetId(color_id), scale);
    }

    /// `UpdateFogOfWar(all)`: each visible point's visibility from the terrain's tile viewer counts, and the
    /// visible water and space shares.
    pub fn update_fog_of_war(&mut self, terrain: &TerrainField, all_visible: bool) {
        let fog = GeTerrainFog {
            visible_row_count: self.visible_rows.len(),
            bottom_left_x: self.visible_bottom_left_x,
            bottom_left_y: self.visible_bottom_left_y,
            tile_width: self.visible_tile_width,
            tile_height: self.visible_tile_height,
            num_visible_tiles: self.num_visible_tiles,
            all_visible,
        };
        let view = terrain.view();
        let terrain_vis = &self.a.terrain_visible;
        let water_vis = &self.a.water_visible;
        let terrain_visibility = &mut self.a.terrain_visibility;
        if let Some((water, space)) = terrain_mesh::fog_of_war(
            &view,
            &fog,
            |i, j| terrain_vis[i][j] != 0,
            |i, j| water_vis[i][j] != 0,
            |i, j, v| terrain_visibility[i][j] = v,
            |_i, _j, _v| {},
        ) {
            self.visible_water_percentage = water;
            self.visible_space_percentage = space;
            terrain.set_visible_percentages(water, space);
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
        let last = WATER_LAST_TIME.load(Ordering::Relaxed);
        let m = tm(p);
        let (last, from) = if last == WATER_RESTART { (0, 0) } else { (last as u32, m.water_animation_frame) };
        let Some((frame, new_last)) =
            terrain_water::water_animation_step(now, last, m.water_animation_period, from, frames)
        else {
            return;
        };
        m.water_animation_frame = frame;
        WATER_LAST_TIME.store(new_last as u64, Ordering::Relaxed);
        for i in 0..frames {
            let index = (frame.wrapping_add(i) % frames) as isize;
            let texture = Self::op(p, EeGeTmOp::SetTexture, set, index, 1) as usize;
            let m = tm(p);
            if let Some(slot) = m.water_materials.get_mut(i as usize) {
                *slot = texture;
            }
            m.water_animation[i as usize] = texture;
        }
    }

    /// TEST ONLY (the renderer's reference scenes: `ee_game` fixture/scene.rs's freeze): the water animation
    /// restarted: the next step runs from time 0 and frame 0, so its frame is the frozen clock's own (its whole
    /// periods since 0), whatever meshes and frames ran before.
    pub fn restart_water_animation() {
        WATER_LAST_TIME.store(WATER_RESTART, Ordering::Relaxed);
    }

    /// `UpdateVisibleTerrain(camera, viewport, ...)`: the frame planned for the viewport over the map's terrain
    /// (`terrain_visible.rs`), the last frame's materials released, the material lists rebuilt from the plan's
    /// textures (each referenced), the skirt and cliff vertices made and the polygon arrays filled from the plan's
    /// vertex references.
    ///
    /// # Safety
    /// `p` is live; the terrain has rows; `viewport` is valid.
    pub unsafe fn update_visible_terrain(
        p: *mut Self,
        terrain: &TerrainField,
        viewport: *const GeViewport,
        orthographic: bool,
    ) {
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
        m.texture_ranks = if m.pinned_texture_order {
            terrain_visible::texture_ranks(&sets, &m.space_cliff_textures)
        } else {
            HashMap::new()
        };
        let order = if m.pinned_texture_order { TextureOrder::Ranked(&m.texture_ranks) } else { TextureOrder::Address };
        let edges = terrain.edges();
        let input = GeVisibleInput {
            view: terrain.view(),
            left_edge: edges[0],
            top_edge: edges[1],
            right_edge: edges[2],
            bottom_edge: edges[3],
            space_tile_count: terrain.space_tile_count(),
            texture_sets: &sets,
            space_cliff_textures: &m.space_cliff_textures,
            water_texture_indices: m.a.water_texture_indices.as_flattened(),
            side: SIDE as u32,
            order,
        };
        let plan = terrain_visible::update_visible_terrain(&input, &*viewport, orthographic);
        m.a.terrain_visible.as_flattened_mut().copy_from_slice(&plan.terrain_visible[..SIDE * SIDE]);
        m.a.water_visible.as_flattened_mut().copy_from_slice(&plan.water_visible[..SIDE * SIDE]);
        m.visible_poly_count = plan.visible_poly_count;
        m.num_visible_tiles = plan.num_visible_tiles;
        terrain.set_visible_tile_count(plan.num_visible_tiles);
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
        m.water_materials = m.water_animation.clone();
        // the terrain materials: the plan's textures in order (the map keeps a repeated texture's first index),
        // each referenced once per entry
        for (k, &texture) in plan.materials.iter().enumerate() {
            let m = tm(p);
            m.terrain_map.entry(texture).or_insert(k as u32);
            m.terrain_materials.push(texture);
            if texture != 0 {
                Self::op(p, EeGeTmOp::TexReference, texture, 0, 0);
            }
        }
        tm(p).plan = plan;
    }

    /// The last frame's visible plan.
    pub fn plan(&self) -> &terrain_visible::VisiblePlan {
        &self.plan
    }

    /// The water materials' textures, in list order (material i shows the water animation's frame after i).
    pub fn water_textures(&self) -> Vec<usize> {
        self.water_materials.clone()
    }

    /// The fog of war's visibility of the visible window's terrain point `[a][b]` (None: not a visible point).
    pub fn point_visibility(&self, a: u32, b: u32) -> Option<f32> {
        let (a, b) = (a as usize, b as usize);
        (a < SIDE && b < SIDE && self.a.terrain_visible[a][b] != 0).then(|| self.a.terrain_visibility[a][b])
    }

    /// `mTerrainMaterialMap` in its order (the draw order): (texture, first material index), by address, or by
    /// rank when the order is pinned.
    pub fn material_map_in_order(&self) -> Vec<(usize, u32)> {
        let mut entries: Vec<(usize, u32)> = self.terrain_map.iter().map(|(&t, &i)| (t, i)).collect();
        if self.pinned_texture_order {
            let order = TextureOrder::Ranked(&self.texture_ranks);
            entries.sort_by_key(|&(texture, _)| (order.key(texture), texture));
        }
        entries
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
        EeGeTmVal::EdgeVertexCount => m.plan.edge_points.len() as u32,
        EeGeTmVal::CliffVertexCount => m.plan.cliff_points.len() as u32,
        EeGeTmVal::BottomLeftX => m.visible_bottom_left_x,
        EeGeTmVal::BottomLeftY => m.visible_bottom_left_y,
        EeGeTmVal::VisibleTileWidth => m.visible_tile_width,
        EeGeTmVal::VisibleTileHeight => m.visible_tile_height,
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
        EeGeTmVal::VisibleWaterPercentage => m.visible_water_percentage,
        EeGeTmVal::VisibleSpacePercentage => m.visible_space_percentage,
        _ => 0.0,
    }
}

/// `RegisterTextureSet(set, id)`: returns the new id (the mesh deletes the set).
pub fn ee_ge_tm_register_texture_set(m: &mut EeGeTerrainMesh, set: *mut c_void) -> u32 {
    m.texture_sets.push(set as usize);
    (m.texture_sets.len() - 1) as u32
}

/// `RegisterTextureSet(set, outID)` as the C++ returns it: the id into `out`, 0.
///
/// # Safety
/// `p` is live; `out` is valid for a write.
pub unsafe fn ee_ge_tm_register_texture_set_out(p: *mut EeGeTerrainMesh, set: *mut c_void, out: *mut u32) -> i32 {
    *out = ee_ge_tm_register_texture_set(&mut *p, set);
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

#[cfg(test)]
#[path = "tmobj_tests.rs"]
mod tests;

/// The map's points as the new renderer's terrain reads them (`renderer::terrain`): the terrain's heights and
/// normals, the mesh's colour table.
pub struct MeshPoints<'a> {
    mesh: &'a EeGeTerrainMesh,
    terrain: &'a TerrainField,
    size: (u32, u32),
}

impl<'a> MeshPoints<'a> {
    pub fn new(mesh: &'a EeGeTerrainMesh, terrain: &'a TerrainField) -> Self {
        let rows = &terrain.view().point_rows;
        let width = rows.iter().map(|r| r.start + r.count).max().unwrap_or(0);
        MeshPoints { mesh, terrain, size: (width, rows.len() as u32) }
    }
}

impl crate::renderer::terrain::TerrainPoints for MeshPoints<'_> {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn point(&self, x: u32, y: u32) -> Option<crate::renderer::terrain::PointFacts> {
        let view = self.terrain.view();
        let row = view.point_rows.get(y as usize)?;
        if x.wrapping_sub(row.start) >= row.count {
            return None;
        }
        let p = view.point(x, y);
        let n = p.normal?;
        Some(crate::renderer::terrain::PointFacts {
            z: p.z,
            normal: [n.x, n.y, n.z],
            color: self.mesh.vertex_color(self.terrain, x, y),
        })
    }
}

impl EeGeTerrainMesh {
    /// The new renderer's window over the last frame's visible points (`rect`): each point's fog of war visibility
    /// (0 where it is not a visible point), under water its height with the water's ripple, and the water's surface
    /// height over it, at the water clock `time` (as `TransformToCamera` moves them).
    pub fn terrain_window(
        &self,
        terrain: &TerrainField,
        rect: crate::renderer::terrain::PointRect,
        ripple: crate::renderer::terrain::Ripple,
        time: f32,
    ) -> crate::renderer::terrain::WindowUpload {
        use crate::renderer::terrain::{terrain_ripple, water_height, water_texel, window_texel};
        let (x0, y0) = (self.plan.bottom_left_x, self.plan.bottom_left_y);
        let mut texels = Vec::with_capacity((rect.w * rect.h) as usize);
        for y in rect.y..rect.y + rect.h {
            for x in rect.x..rect.x + rect.w {
                let texel = match self.point_visibility(x.wrapping_sub(x0), y.wrapping_sub(y0)) {
                    Some(v) => {
                        let z = terrain.z(x, y);
                        water_texel(v, terrain_ripple((x, y), z, time, ripple), water_height((x, y), z, time, ripple))
                    }
                    None => window_texel(0.0, None),
                };
                texels.push(texel);
            }
        }
        crate::renderer::terrain::WindowUpload { rect, texels }
    }
}
