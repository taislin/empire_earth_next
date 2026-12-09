//! The terrain's render state (R4 step 2; it was `GETerrainMesh`'s drawing half, `ge/tmobj.rs`, behind the GE
//! object): the registered texture sets, the colour table, the water animation and the last visible frame (the
//! plan, the materials it references, the fog of war's point visibility). Each map owns one (`ee_game` keeps it in
//! the map's render slot); the terrain itself, the height field the simulation reads, is `ee_sim::terrain::TerrainField`,
//! passed in.
//!
//! The textures are the GE textures' addresses (`GETexture*`, opaque keys here: the classic's draw order compares
//! them) until GE's texture objects retire; the state counts its references to them through [`TextureRefs`].

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::ge::texture::texture_set_slot;
use crate::ge::viewport::GeViewport;
use crate::renderer::terrain::{PointFacts, PointRect, Ripple, TerrainPoints, WindowUpload};
use crate::renderer::terrain_visible::{self, GeTextureSetView, GeVisibleInput, TextureOrder, VisiblePlan};
use crate::renderer::terrain_water::{self, WATER_GRID};
use ee_sim::terrain::mesh::{self as terrain_mesh, GeTerrainFog};
use ee_sim::terrain::TerrainField;

/// `GETM_VISIBLE_POINTS`: the side of the visible point arrays.
pub const VISIBLE_SIDE: usize = 257;
const SIDE: usize = VISIBLE_SIDE;
const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

/// How the terrain counts its references to its textures (`GETexture::Reference` / `Dereference`; a test counts
/// them itself). Each is called only with a texture the terrain was given ([`TerrainTextureSet::set`],
/// [`TerrainRender::set_space_cliff_textures`]) and holds a reference to.
#[derive(Clone, Copy)]
pub struct TextureRefs {
    pub reference: fn(usize),
    pub dereference: fn(usize),
}

/// A registered texture set's id (`RegisterTextureSet`'s: the order of registration).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextureSetId(pub u32);

/// `GETextureSet`: a width x height grid of a terrain's textures, each referenced while it is in the grid.
pub struct TerrainTextureSet {
    /// `mTextures[x][y]` (`x * height + y`); 0: none.
    textures: Vec<usize>,
    width: u32,
    height: u32,
    coverage: u32,
    refs: TextureRefs,
}

impl TerrainTextureSet {
    /// `GETextureSet(width, height, coverage)`: every slot empty.
    pub fn new(width: u32, height: u32, coverage: u32, refs: TextureRefs) -> Self {
        let textures = vec![0; width as usize * height as usize];
        TerrainTextureSet { textures, width, height, coverage, refs }
    }

    fn at(&self, x: u32, y: u32) -> usize {
        x as usize * self.height as usize + y as usize
    }

    /// `SetTexture(x, y, texture)`: the old texture released, the new one (0: none) referenced.
    ///
    /// # Safety
    /// `texture` is 0 or a live texture the set's [`TextureRefs`] count; the slot is inside the grid.
    pub unsafe fn set(&mut self, x: u32, y: u32, texture: usize) {
        let i = self.at(x, y);
        if self.textures[i] != 0 {
            (self.refs.dereference)(self.textures[i]);
        }
        self.textures[i] = texture;
        if texture != 0 {
            (self.refs.reference)(texture);
        }
    }

    /// `GetTexture(x, y)`: tile (x, y)'s texture (its slot in the grid by the coverage).
    pub fn texture(&self, x: u32, y: u32) -> usize {
        let (x, y) = texture_set_slot(x, y, self.coverage, self.width, self.height);
        self.textures[self.at(x, y)]
    }

    /// `GetTextureAt(column, row)`.
    pub fn texture_at(&self, column: u32, row: u32) -> usize {
        self.textures[self.at(column, row)]
    }

    /// `GetNumTexturesInWidth()`, `GetNumTexturesInHeight()`.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn view(&self) -> GeTextureSetView<'_> {
        GeTextureSetView { textures: &self.textures, width: self.width, height: self.height, coverage: self.coverage }
    }
}

impl Drop for TerrainTextureSet {
    /// `~GETextureSet`: every texture in the grid released, column by column.
    fn drop(&mut self) {
        for &t in self.textures.iter().filter(|&&t| t != 0) {
            (self.refs.dereference)(t);
        }
    }
}

/// An unregistered id's view (its slot is NULL).
const EMPTY_SET: GeTextureSetView<'static> = GeTextureSetView { textures: &[], width: 0, height: 0, coverage: 0 };

/// `sWaterLastTime`: the last water step's time, shared by every map's terrain as the original's file static (a
/// u32; or [`WATER_RESTART`]).
static WATER_LAST_TIME: AtomicU64 = AtomicU64::new(0);

/// TEST ONLY: `WATER_LAST_TIME` after [`TerrainRender::restart_water_animation`]: the next step runs from time 0
/// and frame 0 (no u32 time is this value).
const WATER_RESTART: u64 = u64::MAX;

/// The terrain's render state.
pub struct TerrainRender {
    refs: TextureRefs,
    /// `mRegisteredTextureSets` (None: a NULL registered for a missing terrain).
    texture_sets: Vec<Option<TerrainTextureSet>>,
    color_table: Box<[[f32; 3]; 256]>,
    water_color: [f32; 3],
    /// The fog of war's visibility of each visible point (`[a][b]` at `a * SIDE + b`).
    terrain_visibility: Vec<f32>,
    /// `SetGlobalWaterState`'s 33 x 33 water texture grid (`[i][j]` at `i * WATER_GRID + j`).
    water_texture_indices: Vec<u32>,
    /// `mTerrainMaterialMap` (texture -> first list index; `std::map` order is the address order) and the textures.
    terrain_map: BTreeMap<usize, u32>,
    terrain_materials: Vec<usize>,
    /// `mWaterAnimationMaterialList`'s textures (one per water frame) and `mWaterMaterialList`'s.
    water_animation: Vec<usize>,
    water_materials: Vec<usize>,
    space_cliff_textures: Vec<usize>,
    visible_water_percentage: f32,
    visible_space_percentage: f32,
    water_animation_frame: u32,
    global_water_set: TextureSetId,
    water_animation_period: u32,
    /// TEST ONLY (`EE_SIM_CAPTURE` set, as the colour fractal's seed): the textures ordered by rank, not address
    /// ([`TextureOrder::Ranked`]), so a tile's base layer and the materials' draw order are the same every run.
    pinned_texture_order: bool,
    /// The ranks of the last frame (empty unless pinned).
    texture_ranks: HashMap<usize, u32>,
    /// The last frame's plan (its rows, window, visible points, polygons and materials).
    plan: VisiblePlan,
}

impl TerrainRender {
    /// `GETerrainMesh()`'s drawing half: no texture set, a white colour table, no frame, the default water animation
    /// (period 80).
    pub fn new(refs: TextureRefs) -> Self {
        TerrainRender {
            refs,
            texture_sets: Vec::new(),
            color_table: Box::new([WHITE; 256]),
            water_color: WHITE,
            terrain_visibility: vec![0.0; SIDE * SIDE],
            water_texture_indices: vec![0; WATER_GRID * WATER_GRID],
            terrain_map: BTreeMap::new(),
            terrain_materials: Vec::new(),
            water_animation: Vec::new(),
            water_materials: Vec::new(),
            space_cliff_textures: Vec::new(),
            visible_water_percentage: 0.0,
            visible_space_percentage: 0.0,
            water_animation_frame: 0,
            global_water_set: TextureSetId(0),
            water_animation_period: 80,
            pinned_texture_order: !cfg!(test) && std::env::var_os("EE_SIM_CAPTURE").is_some(),
            texture_ranks: HashMap::new(),
            plan: VisiblePlan::default(),
        }
    }

    // ---- the texture sets

    /// `RegisterTextureSet(set)`: the new set's id (the state owns the set; None registers a missing terrain's NULL).
    pub fn register_texture_set(&mut self, set: Option<TerrainTextureSet>) -> TextureSetId {
        self.texture_sets.push(set);
        TextureSetId((self.texture_sets.len() - 1) as u32)
    }

    /// `GetRegisteredTextureSet(id)` (None past the registered ones, or for a NULL).
    pub fn texture_set(&self, id: TextureSetId) -> Option<&TerrainTextureSet> {
        self.texture_sets.get(id.0 as usize).and_then(Option::as_ref)
    }

    /// `GetRegisteredTextureSet(id)`, to change its textures.
    pub fn texture_set_mut(&mut self, id: TextureSetId) -> Option<&mut TerrainTextureSet> {
        self.texture_sets.get_mut(id.0 as usize).and_then(Option::as_mut)
    }

    /// The registered texture sets as `TerrainField::load` checks a tile's set id: 1 for a registered, non-NULL
    /// set.
    pub fn valid_texture_sets(&self) -> [u8; 256] {
        let mut valid = [0u8; 256];
        for (i, v) in valid.iter_mut().enumerate() {
            *v = u8::from(self.texture_sets.get(i).is_some_and(Option::is_some));
        }
        valid
    }

    /// `SetSpaceCliffTextures(textures)`.
    ///
    /// # Safety
    /// Each texture is 0 or a live texture the state's [`TextureRefs`] count, live while it is set (a frame
    /// references the ones it draws).
    pub unsafe fn set_space_cliff_textures(&mut self, textures: &[usize]) {
        self.space_cliff_textures = textures.to_vec();
    }

    /// `NumSpaceCliffTextures`.
    pub fn space_cliff_texture_count(&self) -> usize {
        self.space_cliff_textures.len()
    }

    // ---- the colours

    /// `SetColorTable(colors)`: up to 256 colours, the rest white.
    pub fn set_color_table(&mut self, colors: &[[f32; 3]]) {
        for (i, slot) in self.color_table.iter_mut().enumerate() {
            *slot = colors.get(i).copied().unwrap_or(WHITE);
        }
    }

    /// `GetVertexColor(x, y)`: the colour table's entry of the terrain point's index.
    pub fn vertex_color(&self, terrain: &TerrainField, x: u32, y: u32) -> [f32; 3] {
        self.color_table[terrain.point(x, y).color_table_index as usize]
    }

    /// `GetWaterColor`: the water colour (white: nothing sets it).
    pub fn water_color(&self) -> [f32; 3] {
        self.water_color
    }

    // ---- the water

    /// `SetGlobalWaterState(set, colors, period, scale)`: the water's texture set (its textures the animation
    /// frames) and period, the 33 x 33 texture grid; the terrain's water colours (every underwater point
    /// recoloured).
    pub fn set_global_water_state(
        &mut self,
        terrain: &mut TerrainField,
        set_id: TextureSetId,
        color_id: u32,
        period: u32,
        scale: f32,
    ) {
        self.global_water_set = set_id;
        self.water_animation_period = period;
        self.water_animation.clear();
        let set = self.texture_sets.get(set_id.0 as usize).and_then(Option::as_ref);
        let (width, height) = set.map_or((0, 0), TerrainTextureSet::size);
        if let Some(set) = set {
            for i in 0..width {
                for j in 0..height {
                    self.water_animation.push(set.texture(i, j));
                }
            }
        }
        let grid = terrain_water::water_texture_indices(height.wrapping_mul(width) as i32);
        for (dst, src) in self.water_texture_indices.chunks_mut(WATER_GRID).zip(grid.iter()) {
            dst.copy_from_slice(src);
        }
        terrain.set_water_colors(ee_sim::terrain::ColorSetId(color_id), scale);
    }

    /// `GetGlobalWaterSetID`: the water's texture set.
    pub fn global_water_set(&self) -> TextureSetId {
        self.global_water_set
    }

    /// `UpdateWaterAnimation()` at the clock's `now` (`TMGetTime`): the whole periods elapsed since the last step
    /// advance the water frame, and every water material shows its new frame.
    pub fn update_water_animation(&mut self, now: u32) {
        let frames = self.water_animation.len() as u32;
        let last = WATER_LAST_TIME.load(Ordering::Relaxed);
        let (last, from) = if last == WATER_RESTART { (0, 0) } else { (last as u32, self.water_animation_frame) };
        let Some((frame, new_last)) =
            terrain_water::water_animation_step(now, last, self.water_animation_period, from, frames)
        else {
            return;
        };
        self.water_animation_frame = frame;
        WATER_LAST_TIME.store(u64::from(new_last), Ordering::Relaxed);
        let set = self.texture_sets.get(self.global_water_set.0 as usize).and_then(Option::as_ref);
        for i in 0..frames {
            let index = frame.wrapping_add(i) % frames;
            let texture = set.map_or(0, |s| s.texture(index, 1));
            if let Some(slot) = self.water_materials.get_mut(i as usize) {
                *slot = texture;
            }
            self.water_animation[i as usize] = texture;
        }
    }

    /// TEST ONLY (the renderer's reference scenes: `ee_game` fixture/scene.rs's freeze): the water animation
    /// restarted: the next step runs from time 0 and frame 0, so its frame is the frozen clock's own (its whole
    /// periods since 0), whatever maps and frames ran before.
    pub fn restart_water_animation() {
        WATER_LAST_TIME.store(WATER_RESTART, Ordering::Relaxed);
    }

    /// The water materials' textures, in list order (material i shows the water animation's frame after i).
    pub fn water_textures(&self) -> &[usize] {
        &self.water_materials
    }

    // ---- the frame

    /// `UpdateVisibleTerrain(camera, viewport, ...)`: the frame planned for the viewport over the map's terrain
    /// (`terrain_visible.rs`), the last frame's materials released and the material lists rebuilt from the plan's
    /// textures (each referenced).
    pub fn update_visible_terrain(&mut self, terrain: &TerrainField, viewport: &GeViewport, orthographic: bool) {
        // an unregistered id's slot is NULL: an empty view
        let sets: Vec<GeTextureSetView<'_>> =
            self.texture_sets.iter().map(|s| s.as_ref().map_or(EMPTY_SET, TerrainTextureSet::view)).collect();
        let ranks = if self.pinned_texture_order {
            terrain_visible::texture_ranks(&sets, &self.space_cliff_textures)
        } else {
            HashMap::new()
        };
        let order = if self.pinned_texture_order { TextureOrder::Ranked(&ranks) } else { TextureOrder::Address };
        let edges = terrain.edges();
        let input = GeVisibleInput {
            view: terrain.view(),
            left_edge: edges[0],
            top_edge: edges[1],
            right_edge: edges[2],
            bottom_edge: edges[3],
            space_tile_count: terrain.space_tile_count(),
            texture_sets: &sets,
            space_cliff_textures: &self.space_cliff_textures,
            water_texture_indices: &self.water_texture_indices,
            side: SIDE as u32,
            order,
        };
        let plan = terrain_visible::update_visible_terrain(&input, viewport, orthographic);
        self.texture_ranks = ranks;
        terrain.set_visible_tile_count(plan.num_visible_tiles);
        // the last frame's materials released, the lists rebuilt (the water list from the animation frames)
        self.release_terrain_textures();
        self.terrain_map.clear();
        self.terrain_materials.clear();
        self.water_materials = self.water_animation.clone();
        // the terrain materials: the plan's textures in order (the map keeps a repeated texture's first index),
        // each referenced once per entry
        for (k, &texture) in plan.materials.iter().enumerate() {
            self.terrain_map.entry(texture).or_insert(k as u32);
            self.terrain_materials.push(texture);
            if texture != 0 {
                (self.refs.reference)(texture);
            }
        }
        self.plan = plan;
    }

    /// Every texture of the terrain material map released, in the map's order (the water map was always empty).
    fn release_terrain_textures(&mut self) {
        for &texture in self.terrain_map.keys().filter(|&&t| t != 0) {
            (self.refs.dereference)(texture);
        }
    }

    /// The last frame's plan.
    pub fn plan(&self) -> &VisiblePlan {
        &self.plan
    }

    /// `GetVisibleTileRow`s: the last frame's visible tile rows, each (y, first x, last x).
    pub fn visible_rows(&self) -> &[[i32; 3]] {
        self.plan.rows.as_chunks::<3>().0
    }

    /// `GetTerrainVisibleBottomLeftIndices`: the visible window's bottom-left point.
    pub fn visible_bottom_left(&self) -> (u32, u32) {
        (self.plan.bottom_left_x, self.plan.bottom_left_y)
    }

    /// `GetTerrainVisibleTileDimensions`: the visible window's width and height in tiles.
    pub fn visible_tile_size(&self) -> (u32, u32) {
        (self.plan.tile_width, self.plan.tile_height)
    }

    /// `GetVisibleWaterPercentage`: the visible water's share, as the last fog of war counted it.
    pub fn visible_water_percentage(&self) -> f32 {
        self.visible_water_percentage
    }

    /// `UpdateFogOfWar(all)`: each visible point's visibility from the terrain's tile viewer counts, and the
    /// visible water and space shares.
    pub fn update_fog_of_war(&mut self, terrain: &TerrainField, all_visible: bool) {
        let plan = &self.plan;
        let fog = GeTerrainFog {
            visible_row_count: plan.rows.len() / 3,
            bottom_left_x: plan.bottom_left_x,
            bottom_left_y: plan.bottom_left_y,
            tile_width: plan.tile_width,
            tile_height: plan.tile_height,
            num_visible_tiles: plan.num_visible_tiles,
            all_visible,
        };
        let view = terrain.view();
        let terrain_visibility = &mut self.terrain_visibility;
        if let Some((water, space)) = terrain_mesh::fog_of_war(
            &view,
            &fog,
            |i, j| plan.terrain_visible[i * SIDE + j] != 0,
            |i, j| plan.water_visible[i * SIDE + j] != 0,
            |i, j, v| terrain_visibility[i * SIDE + j] = v,
            |_i, _j, _v| {},
        ) {
            self.visible_water_percentage = water;
            self.visible_space_percentage = space;
            terrain.set_visible_percentages(water, space);
        }
    }

    /// The fog of war's visibility of the visible window's terrain point `[a][b]` (None: not a visible point).
    pub fn point_visibility(&self, a: u32, b: u32) -> Option<f32> {
        let (a, b) = (a as usize, b as usize);
        let i = a * SIDE + b;
        (a < SIDE && b < SIDE && self.plan.terrain_visible.get(i).is_some_and(|&v| v != 0))
            .then(|| self.terrain_visibility[i])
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

    /// The map's points as the new renderer's terrain reads them.
    pub fn points<'a>(&'a self, terrain: &'a TerrainField) -> RenderPoints<'a> {
        let rows = &terrain.view().point_rows;
        let width = rows.iter().map(|r| r.start + r.count).max().unwrap_or(0);
        RenderPoints { render: self, terrain, size: (width, rows.len() as u32) }
    }

    /// The new renderer's window over the last frame's visible points (`rect`): each point's fog of war visibility
    /// (0 where it is not a visible point), under water its height with the water's ripple, and the water's surface
    /// height over it, at the water clock `time` (as `TransformToCamera` moves them).
    pub fn terrain_window(&self, terrain: &TerrainField, rect: PointRect, ripple: Ripple, time: f32) -> WindowUpload {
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
        WindowUpload { rect, texels }
    }
}

impl Drop for TerrainRender {
    /// `~GETerrainMesh`: the texture sets deleted (each releases its textures), then every texture of the terrain
    /// materials released.
    fn drop(&mut self) {
        self.texture_sets.clear();
        self.release_terrain_textures();
    }
}

/// The map's points as the new renderer's terrain reads them (`renderer::terrain`): the terrain's heights and
/// normals, the state's colour table.
pub struct RenderPoints<'a> {
    render: &'a TerrainRender,
    terrain: &'a TerrainField,
    size: (u32, u32),
}

impl TerrainPoints for RenderPoints<'_> {
    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn point(&self, x: u32, y: u32) -> Option<PointFacts> {
        let view = self.terrain.view();
        let row = view.point_rows.get(y as usize)?;
        if x.wrapping_sub(row.start) >= row.count {
            return None;
        }
        let p = view.point(x, y);
        let n = p.normal?;
        Some(PointFacts { z: p.z, normal: [n.x, n.y, n.z], color: self.render.vertex_color(self.terrain, x, y) })
    }
}

#[cfg(test)]
#[path = "terrain_state_tests.rs"]
mod tests;
