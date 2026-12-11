//! The game's side of a random map (`EERandomMap.cpp`): the passes between and after the generator's PIM steps that
//! turn the generator state into the `EEMap`'s heights, terrain and units.
//!
//! The state stays the C++'s (`EERandomMapData`, the generator PIMs' struct): the grids are reached through their row
//! pointers (`std::vector<std::vector<T>>` rows, [`EeRmapGameState`]), the lists through flat copies made for the call.
//! The map, the terrain mesh and the unit classes are the host's ([`GameHost`]).
//! The two random streams (`mRandom`, `mRandomIntegers`) are drawn here from their seeds, which go back into the state.
//!
//! Simulation input: every float operation is the C++'s, in its order (RUST_PLAN 2.1); unsigned arithmetic wraps as
//! the C++'s `unsigned long` did.

use crate::rmap::generator::aoi_noise;
use crate::rmap::map::{Feature, Object, Rect};
use crate::rmap::math::{floor, floor_unsigned, lrintf, um_cos, um_sin, Point};
use ee_base::random::URandom;
use ee_base::util::EeUtilFractal;

/// `kRMMinimumPlayerDistance`: the least distance between two players' starts.
const MINIMUM_PLAYER_DISTANCE: f32 = 6.0;
/// `kRMRingScale`: the player ring's radius per tile of the map past the flat area.
const RING_SCALE: f32 = 0.35355338;
/// `kRMElevationOffset`: a terrain's texture index is its elevation (in tile units) minus this.
const ELEVATION_OFFSET: f32 = -10.0;
/// `kHeightEpsilon` (EECPAttackSubGroup.cpp): a terrain's ambient unit chance is a percentage.
const HEIGHT_EPSILON: f32 = 0.01;

/// EE-SIM's `--map-start`: the start kind the options file would carry (0 capitol .. 4 planetfall), -1 none.
pub static AOI_START_OVERRIDE: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

/// `--map-start KIND` (EE-SIM): the start kind for the next map; a negative value clears it.
pub fn set_aoi_start_override(kind: i32) {
    AOI_START_OVERRIDE.store(kind, std::sync::atomic::Ordering::Relaxed);
}

const TERRAIN_CLIFF: i32 = 9;
const TERRAIN_DEEP_WATER: i32 = 1;
const TERRAIN_SHALLOW_WATER: i32 = 10;
const TERRAIN_SPACE: i32 = 12;

/// The game's water terrains (`EETerrainTable`: deep water 1, shallow water 10).
fn terrain_is_water(terrain: i32) -> bool {
    terrain == TERRAIN_DEEP_WATER || terrain == TERRAIN_SHALLOW_WATER
}

const RESOURCE_FOOD: i32 = 2;
const RESOURCE_WOOD: i32 = 3;
const RESOURCE_STONE: i32 = 4;
const RESOURCE_GOLD: i32 = 5;
const RESOURCE_IRON: i32 = 6;

const MAP_PLANETS: u32 = 4;
const MAP_EARTH_OR_MARS: u32 = 8 | 0x10;
const MAP_MARS: u32 = 0x10;

/// A tile cell with land on it: its low 15 bits.
const TILE_LAND_MASK: u32 = 0x7fff;
/// The land value the space fill and the wall lines write.
const TILE_LAND: u32 = 0x400;
/// A cell at or above this is a cliff.
const TILE_CLIFF: u32 = 0x8000;

/// One of the state's grids, `[x][y]`, `n` rows of `n` cells.
pub struct Rows<'a, T> {
    cells: &'a [std::cell::Cell<T>],
    n: usize,
}

impl<'a, T: Copy> Rows<'a, T> {
    pub fn from_grid(grid: &'a mut crate::rmap::map::Grid<T>) -> Self {
        let n = grid.size as usize;
        if grid.data.len() < n * n {
            return Rows { cells: &[], n: 0 };
        }
        Self::from_flat(&mut grid.data, grid.size)
    }

    pub fn from_flat(slice: &'a mut [T], n: u32) -> Self {
        let cells = std::cell::Cell::from_mut(slice).as_slice_of_cells();
        Rows { cells, n: n as usize }
    }

    /// The rows (and cells per row): the C++'s `grid.size()`.
    pub fn len(&self) -> u32 {
        self.n as u32
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    pub fn get(&self, x: u32, y: u32) -> T {
        let n = self.n;
        assert!((x as usize) < n && (y as usize) < n, "random map grid cell ({x}, {y}) past {n}");
        self.cells[x as usize * n + y as usize].get()
    }

    pub fn set(&self, x: u32, y: u32, value: T) {
        let n = self.n;
        assert!((x as usize) < n && (y as usize) < n, "random map grid cell ({x}, {y}) past {n}");
        self.cells[x as usize * n + y as usize].set(value);
    }
}

/// One of the generator's players as the game passes read it (`EERMPlayer`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRmapGamePlayer {
    pub position: Point,
    /// The game's player number (`mIndex`: `(*mGamePlayers)[mIndex]`).
    pub index: u32,
    pub is_neutral: u8,
}

/// `EERMWall`: a start wall, relative to the player's tile.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRmapGameWall {
    pub start_x: i32,
    pub start_y: i32,
    pub end_x: i32,
    pub end_y: i32,
    pub unit_type: i32,
}

/// `EERMNamedEntry`'s numbers: the unit class a script unit name stands for, and its tile size.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRmapGameUnitName {
    pub unit_class: i32,
    pub size: u32,
}

/// `EERMTerrain`'s textures: one per elevation, -10 to 20 tile units.
#[derive(Clone, Copy, Debug)]
pub struct EeRmapGameTerrain {
    pub textures: [i32; 31],
}

/// `EERMTerrainRegion`: fractal values `from..=to` (plus the cliff, Mars or band hundreds) paint terrain `terrain`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRmapGameRegion {
    pub from: i32,
    pub to: i32,
    pub terrain: u32,
}

/// `EERMForest`; its tree types are `forest_tree_types[tree_types_start..][..tree_types_len]`.
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRmapGameForest {
    pub tree_types_start: u32,
    pub tree_types_len: u32,
    pub terrain_texture: i32,
}

/// Scalar configuration that the game passes read of `EERandomMapData`.
pub struct EeRmapGameState {
    /// `mGridSize` (the grids hold one more row and column).
    pub grid_size: u32,
    pub maximum_y: u32,
    pub map_characteristics: u32,
    pub is_space_map: u8,
    pub half_map_size: f32,
    pub water_border: i32,
    pub ring_center: Point,
    pub flat_area: Rect,
    pub min_int_elevation: i32,
    pub max_int_elevation: i32,
    pub height_map_smoothness: f32,
    pub terrain_chaos: f32,
    pub seed: u32,
    pub num_terrain_bands: u32,
    pub terrain_band_offset: u32,
    pub max_loop_count: u32,
    /// `EEMap::GetF1955F4`: the height of one elevation unit.
    pub tile_unit: f32,
    /// `gSpaceTerrain`: the terrain named "Space".
    pub space_terrain: i32,
    pub random_seed: u32,
    pub random_integers_seed: u32,
    pub resource_terrain_texture: [i32; 7],
    /// `EEGameOptions::mEpochStart` (the start epoch: the landfall transport is the player's epoch's).
    pub start_epoch: i32,
    /// Port: the "Age of AI" map type: no ambient units and no inherited script walls from the generator it borrows.
    pub aoi: u8,
}

/// Borrowed slices for one game pass.
pub struct EeRmapGameLists<'a> {
    pub players: &'a [EeRmapGamePlayer],
    pub features: &'a [Feature],
    pub walls: &'a [EeRmapGameWall],
    pub unit_names: &'a [EeRmapGameUnitName],
    pub terrains: &'a [EeRmapGameTerrain],
    pub terrain_regions: &'a [EeRmapGameRegion],
    pub objects: &'a [Object],
    pub forests: &'a [EeRmapGameForest],
    pub forest_tree_types: &'a [u32],
    pub available_animals: &'a [u32],
}

/// A map tile as the passes read it (`EETile`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeRmapGameTile {
    pub terrain_type: i32,
    pub height: f32,
}

/// A terrain table entry's ambient units (`EETerrainTable`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRmapGameTerrainInfo {
    pub unit_count: u32,
    /// `mAmbientUnitChance`, a percentage.
    pub ambient_chance: i32,
}

/// A unit class as the passes read it (`EEUnitClass`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRmapGameClass {
    pub tile_size: i32,
    pub is_land_citizen: u8,
    pub is_wall: u8,
    /// `mTransportCapacity` (a start's ships take the citizens aboard; 0: none)
    pub transport_capacity: i32,
    /// `mEpoch` (the TOWN start leaves out a building of a later epoch)
    pub epoch: i32,
}

/// The map, the mesh, the tables and the units, for the passes.
pub trait GameHost {
    /// `EEMap::GetTile` (unsigned coordinates: a negative one wraps off the map): `None` off the map.
    fn tile(&mut self, x: u32, y: u32) -> Option<EeRmapGameTile>;
    fn is_edge_tile(&mut self, x: i32, y: i32) -> bool;
    fn paint_terrain(&mut self, x: i32, y: i32, texture: i32);
    /// `EETerrainTable::Get`: `None` for no entry.
    fn terrain(&mut self, texture: i32) -> Option<EeRmapGameTerrainInfo>;
    fn terrain_unit_class(&mut self, texture: i32, index: u32) -> i32;
    fn mesh_z(&mut self, x: u32, y: u32) -> f32;
    fn mesh_set_z(&mut self, x: u32, y: u32, z: f32);
    fn mesh_valid_point(&mut self, x: u32, y: u32) -> bool;
    fn mesh_valid_tile(&mut self, x: u32, y: u32) -> bool;
    fn mesh_set_water_color_set(&mut self, x: u32, y: u32);
    fn mesh_vertex_normal(&mut self, x: u32, y: u32);
    fn mesh_set_is_water(&mut self, x: u32, y: u32, is_water: bool);
    fn mesh_shorelines(&mut self, x: u32, y: u32);
    /// The tile's `mHeight` (the tile exists).
    fn set_tile_height(&mut self, x: u32, y: u32, height: f32);
    /// `EEUnitClassCount()`.
    fn unit_class_count(&mut self) -> u32;
    /// `gUnitClassTable[class]`: `None` when NULL (or past the table).
    fn unit_class(&mut self, class: u32) -> Option<EeRmapGameClass>;
    /// `mTerrainTypes[terrain_type]` of the class.
    fn class_allows_terrain(&mut self, class: u32, terrain_type: i32) -> bool;
    /// `(*mGamePlayers)[player]->mMaxStartingCitizens`.
    fn max_starting_citizens(&mut self, player: u32) -> i32;
    /// `CreateUnitAtPoint` for `(*mGamePlayers)[owner]`; a complex unit is built and paid for. Returns the resource
    /// type (food 2 .. iron 6) of a new resource unit with an amount, else -1.
    fn create_unit_at_point(&mut self, owner: u32, class: u32, x: f32, y: f32, heading: f32) -> i32;
    /// The unit `CreateUnitAtPoint` made (its handle; 0: none). The landfall start boards its citizens on its ships
    /// with it (`EEComplexUnit::LoadCargo`).
    fn create_unit_at_point_handle(&mut self, _owner: u32, _class: u32, _x: f32, _y: f32, _heading: f32) -> u64 {
        0
    }
    /// `CreateUnitAtTile` for `(*mGamePlayers)[owner]`.
    fn create_unit_at_tile(&mut self, owner: u32, class: u32, x: i32, y: i32, heading: f32);
    /// `EERandomMap::PlaceWall` for `(*mGamePlayers)[player]`.
    fn place_wall(&mut self, class: u32, start: Point, end: Point, player: u32);
    /// A wall line's tiles: `InterpolateTo` at 1, truncated to tiles, `EEDropDiagonalCorners` (a line, not one point),
    /// `EEDropRepeatedTiles`.
    fn wall_tiles(&mut self, start: Point, end: Point, out: &mut Vec<(i32, i32)>);
    /// `mWaterPoints.push_back`.
    fn push_water_point(&mut self, point: Point);
}

/// The state for one pass: the grids, the lists and the two random streams.
pub struct Game<'a> {
    pub heights: Rows<'a, f32>,
    pub tiles: Rows<'a, u32>,
    pub claimed_tiles: Rows<'a, u8>,
    pub valid_tiles: Rows<'a, u8>,
    pub s: &'a EeRmapGameState,
    pub players: &'a [EeRmapGamePlayer],
    pub features: &'a [Feature],
    pub walls: &'a [EeRmapGameWall],
    pub unit_names: &'a [EeRmapGameUnitName],
    pub terrains: &'a [EeRmapGameTerrain],
    pub terrain_regions: &'a [EeRmapGameRegion],
    pub objects: &'a [Object],
    pub forests: &'a [EeRmapGameForest],
    pub forest_tree_types: &'a [u32],
    pub available_animals: &'a [u32],
    /// The borrowed generator's ambient units and walls are off for "Age of AI": they can be buildings (space walls).
    pub aoi: bool,
    /// "Age of AI" map options ([layout, rotation, land, climate/zones/swamps/citizens, rivers/lakes/oases/fjords]).
    pub aoi_opts: [i32; 5],
    /// `mRandom`.
    pub random: URandom,
    /// `mRandomIntegers`.
    pub random_integers: URandom,
}

impl<'a> Game<'a> {
    pub fn new(
        s: &'a EeRmapGameState,
        heights: Rows<'a, f32>,
        tiles: Rows<'a, u32>,
        claimed_tiles: Rows<'a, u8>,
        valid_tiles: Rows<'a, u8>,
        lists: EeRmapGameLists<'a>,
        aoi_opts: [i32; 5],
    ) -> Self {
        Game {
            heights,
            tiles,
            claimed_tiles,
            valid_tiles,
            s,
            players: lists.players,
            features: lists.features,
            walls: lists.walls,
            unit_names: lists.unit_names,
            terrains: lists.terrains,
            terrain_regions: lists.terrain_regions,
            objects: lists.objects,
            forests: lists.forests,
            forest_tree_types: lists.forest_tree_types,
            available_animals: lists.available_animals,
            aoi: s.aoi != 0,
            aoi_opts,
            random: URandom { seed: s.random_seed },
            random_integers: URandom { seed: s.random_integers_seed },
        }
    }

    fn is_space_map(&self) -> bool {
        self.s.is_space_map != 0
    }

    /// A `mTiles` cell.
    fn tile_value(&self, x: u32, y: u32) -> u32 {
        self.tiles.get(x, y)
    }

    fn set_tile_value(&self, x: u32, y: u32, value: u32) {
        self.tiles.set(x, y, value);
    }

    /// `EERMIsTileFree`: no land value.
    fn is_tile_free(&self, x: u32, y: u32) -> bool {
        self.tile_value(x, y) & TILE_LAND_MASK == 0
    }

    /// `EERMIsCellSet` over the valid tiles: inside the grid and set.
    fn is_valid_cell(&self, x: u32, y: u32) -> bool {
        let n = self.valid_tiles.len();
        x < n && y < n && self.valid_tiles.get(x, y) != 0
    }

    /// `EERMIsAreaFree`: every cell of the square (clipped to the grid) valid and unclaimed.
    fn is_area_free(&self, x: u32, y: u32, radius: u32) -> bool {
        let size = self.valid_tiles.len();
        let mut left = x.wrapping_sub(radius);
        let mut right = x.wrapping_add(radius);
        let mut bottom = y.wrapping_sub(radius);
        let mut top = y.wrapping_add(radius);
        if left >= size {
            left = 0;
        }
        if bottom >= size {
            bottom = 0;
        }
        if right >= size {
            right = size.wrapping_sub(1);
        }
        if top >= size {
            top = size.wrapping_sub(1);
        }
        let mut result = true;
        let mut cx = left;
        while cx <= right && result {
            let mut cy = bottom;
            while cy <= top && result {
                result = !(self.valid_tiles.get(cx, cy) == 0 || self.claimed_tiles.get(cx, cy) != 0);
                cy = cy.wrapping_add(1);
            }
            cx = cx.wrapping_add(1);
        }
        result
    }

    /// `EERMIsNearEdge`: a corner of the square around the cell off the grid or not valid.
    fn is_near_edge(&self, x: u32, y: u32, radius: u32) -> bool {
        let size = self.valid_tiles.len();
        let left = x.wrapping_sub(radius);
        let right = x.wrapping_add(1).wrapping_add(radius);
        let bottom = y.wrapping_sub(radius);
        let top = y.wrapping_add(1).wrapping_add(radius);
        !(left < size
            && right < size
            && bottom < size
            && top < size
            && self.valid_tiles.get(left, bottom) != 0
            && self.valid_tiles.get(left, top) != 0
            && self.valid_tiles.get(right, bottom) != 0
            && self.valid_tiles.get(right, top) != 0)
    }

    /// `EERMClaimArea`: the `size` x `size` square from the cell, clipped to the grid.
    fn claim_area(&self, x: u32, y: u32, size: u32) {
        let n = self.claimed_tiles.len();
        for i in 0..size {
            for j in 0..size {
                if x.wrapping_add(i) < n && j.wrapping_add(y) < n {
                    self.claimed_tiles.set(x.wrapping_add(i), j.wrapping_add(y), 1);
                }
            }
        }
    }

    fn unit_name(&self, unit_type: i32) -> Option<EeRmapGameUnitName> {
        // the C++ indexes the list unchecked; a script never names a unit type past it
        usize::try_from(unit_type).ok().and_then(|i| self.unit_names.get(i)).copied()
    }

    /// The resource terrain under a new resource unit (`PlaceFeatures`' switch): -1 for none.
    fn resource_texture(&self, resource_type: i32) -> Option<i32> {
        let t = &self.s.resource_terrain_texture;
        match resource_type {
            RESOURCE_FOOD => Some(t[3]),
            RESOURCE_WOOD => Some(t[2]),
            RESOURCE_STONE => Some(t[0]),
            RESOURCE_GOLD => Some(t[1]),
            RESOURCE_IRON => Some(t[6]),
            _ => None,
        }
    }

    /// `EERandomMap::Fn284149`: on space maps fills the empty cells (a disc on Earth and Mars maps, else cells with 5
    /// or more land neighbours), then lists the empty valid map cells as the water points.
    pub fn water_points(&mut self, host: &mut impl GameHost) {
        let size = self.s.grid_size;
        if self.is_space_map() {
            if self.s.map_characteristics & MAP_EARTH_OR_MARS != 0 {
                let radius = (self.s.half_map_size - self.s.water_border as f32) * 0.75;
                for x in 0..size {
                    for y in 0..size {
                        if self.valid_tiles.get(x, y) != 0
                            && self.s.ring_center.distance_to(Point::new(x as f32, y as f32)) <= radius
                            && self.is_tile_free(x, y)
                        {
                            self.set_tile_value(x, y, TILE_LAND);
                        }
                    }
                }
            } else {
                for x in 0..size {
                    for y in 0..size {
                        if self.valid_tiles.get(x, y) == 0 || !self.is_tile_free(x, y) {
                            continue;
                        }
                        let mut value = 0u32;
                        let mut count = 0u32;
                        // the C++'s unsigned loops: from x - 1, which wraps at 0 (and the loop does not run)
                        let mut i = x.wrapping_sub(1);
                        while i <= x.wrapping_add(1) {
                            let mut j = y.wrapping_sub(1);
                            while j <= y.wrapping_add(1) {
                                if !self.is_tile_free(i, j) {
                                    value = self.tile_value(i, j);
                                    count += 1;
                                }
                                j = j.wrapping_add(1);
                            }
                            i = i.wrapping_add(1);
                        }
                        if count >= 5 {
                            self.set_tile_value(x, y, value);
                        }
                    }
                }
            }
        }
        for x in 0..size {
            for y in 0..size {
                if host.tile(x, y).is_none() || !self.is_valid_cell(x, y) || self.tile_value(x, y) & TILE_LAND_MASK != 0
                {
                    continue;
                }
                host.push_water_point(Point::new(x as f32, y as f32));
            }
        }
    }

    /// `EERandomMap::AddNeighbourHeight` (its minimum and maximum are never read).
    fn add_neighbour_height(&self, x: u32, y: u32, sum: &mut f32, count: &mut i32) {
        if !(x < self.s.grid_size) || !(y < self.s.grid_size) || self.valid_tiles.get(x, y) == 0 {
            return;
        }
        *sum += self.heights.get(x, y);
        *count += 1;
    }

    /// `EERandomMap::SmoothHeights`: each height toward its neighbours' mean, edge (space maps: empty) cells kept at
    /// sea level, then the low corners of the tiles straddling the sea level raised to it.
    pub fn smooth_heights(&mut self, host: &mut impl GameHost) {
        let range = (self.s.max_int_elevation.wrapping_sub(self.s.min_int_elevation)) as f32;
        let scale = self.s.tile_unit;
        let minimum = self.s.min_int_elevation as f32;
        let sea_level = -(minimum / range);
        let size = self.s.grid_size as i32;
        for x in 0..size {
            for y in 0..size {
                let (ux, uy) = (x as u32, y as u32);
                if self.valid_tiles.get(ux, uy) == 0 {
                    continue;
                }
                let mut height = self.heights.get(ux, uy);
                let mut sum = 0.0f32;
                let mut count = 0i32;
                for (dx, dy) in [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
                    self.add_neighbour_height((x + dx) as u32, (y + dy) as u32, &mut sum, &mut count);
                }
                sum /= count as f32;
                height = (height * range + minimum) * scale;
                let delta = height - (sum * range + minimum) * scale;
                let delta = if delta < 0.0 { -delta } else { delta };
                if delta >= scale * self.s.height_map_smoothness {
                    self.heights.set(ux, uy, sum);
                }
                if self.is_space_map() {
                    if self.heights.get(ux, uy) < sea_level && self.is_tile_free(ux, uy) {
                        self.heights.set(ux, uy, sea_level);
                    }
                } else {
                    if host.tile(ux, uy).is_some()
                        && host.tile((x - 1) as u32, uy).is_some()
                        && host.tile((x - 1) as u32, (y - 1) as u32).is_some()
                        && host.tile(ux, (y - 1) as u32).is_some()
                    {
                        continue;
                    }
                    if self.heights.get(ux, uy) < sea_level {
                        self.heights.set(ux, uy, sea_level);
                    }
                }
            }
        }
        let below = sea_level + 0.0001;
        for x in 0..size as u32 {
            for y in 0..size as u32 {
                if self.valid_tiles.get(x, y) == 0 || host.tile(x, y).is_none() {
                    continue;
                }
                let mut low = false;
                let mut high = false;
                for (cx, cy) in [(x, y), (x, y + 1), (x + 1, y)] {
                    let h = self.heights.get(cx, cy);
                    if h > sea_level {
                        high = true;
                    } else if h < below {
                        low = true;
                    }
                }
                // the fourth corner: high goes on to the low test; else a tile with no high corner is done
                let h = self.heights.get(x + 1, y + 1);
                if !(h > sea_level) {
                    if h < below {
                        low = true;
                    }
                    if !high {
                        continue;
                    }
                }
                if !low {
                    continue;
                }
                for (cx, cy) in [(x, y), (x, y + 1), (x + 1, y), (x + 1, y + 1)] {
                    if self.heights.get(cx, cy) < sea_level {
                        self.heights.set(cx, cy, sea_level);
                    }
                }
            }
        }
    }

    /// `EERandomMap::Fn288839`: the height grid onto the terrain mesh (clamped, shallow dips flattened, empty
    /// space-map cells painted Space), then the mesh's water, normals, tile heights and shorelines.
    pub fn apply_heights(&mut self, host: &mut impl GameHost) {
        let range = (self.s.max_int_elevation.wrapping_sub(self.s.min_int_elevation)) as f32;
        let scale = self.s.tile_unit;
        let size = self.s.maximum_y.wrapping_add(1);
        let minimum = self.s.min_int_elevation as f32;
        let max_z = self.s.max_int_elevation as f32;
        let min_z = self.s.min_int_elevation as f32;
        for x in 0..size {
            for y in 0..size {
                let mut z = range * self.heights.get(x, y) + minimum;
                if z > max_z {
                    z = max_z;
                } else if z < min_z {
                    z = min_z;
                }
                // (an Age of AI space map keeps its planets' seas: the free cells are space either way)
                if z < 0.0 && (z > -0.25 || (self.is_space_map() && !self.aoi)) {
                    z = 0.0;
                }
                z *= scale;
                if self.is_space_map() && self.is_tile_free(x, y) {
                    if host.mesh_valid_point(x, y) {
                        host.mesh_set_z(x, y, 0.0);
                    }
                    host.paint_terrain(x as i32, y as i32, self.s.space_terrain);
                } else if host.mesh_valid_point(x, y) {
                    host.mesh_set_z(x, y, z);
                    if z < 0.0 {
                        host.mesh_set_water_color_set(x, y);
                    }
                }
            }
        }
        // the C++'s min(): (a) < (b) ? (a) : (b)
        let min = |a: f32, b: f32| if a < b { a } else { b };
        for x in 0..size {
            for y in 0..size {
                if !host.mesh_valid_point(x, y) {
                    continue;
                }
                host.mesh_vertex_normal(x, y);
                if !host.mesh_valid_tile(x, y) {
                    continue;
                }
                let lowest = min(host.mesh_z(x, y), host.mesh_z(x + 1, y));
                let lowest = min(lowest, host.mesh_z(x, y + 1));
                let lowest = min(lowest, host.mesh_z(x + 1, y + 1));
                host.mesh_set_is_water(x, y, lowest < 0.0);
                host.set_tile_height(x, y, lowest);
            }
        }
        for x in 0..size {
            for y in 0..size {
                if host.mesh_valid_tile(x, y) {
                    host.mesh_shorelines(x, y);
                }
            }
        }
    }

    /// `EERMArePlayersConnected`: every player's flat area dry, non-space land, and no two players closer than
    /// `kRMMinimumPlayerDistance`.
    pub fn players_connected(&self, host: &mut impl GameHost) -> bool {
        let flat = self.s.flat_area;
        let mut result = true;
        let mut i = 0;
        while i < self.players.len() && result {
            let p = self.players[i];
            i += 1;
            if p.is_neutral != 0 {
                continue;
            }
            let mut x = floor(p.position.x + flat.left) as u32;
            let bottom = floor(p.position.y + flat.bottom) as u32;
            let right = (floor(p.position.x + flat.right) as u32).wrapping_add(1);
            let top = (floor(p.position.y + flat.top) as u32).wrapping_add(1);
            while x < right && result {
                let mut y = bottom;
                while y < top && result {
                    result = match host.tile(x, y) {
                        Some(t) => t.height >= 0.0 && t.terrain_type != TERRAIN_SPACE,
                        None => false,
                    };
                    y = y.wrapping_add(1);
                }
                x = x.wrapping_add(1);
            }
        }
        // the C++ runs i to size - 1 (unsigned): with no players it would read past them
        let last = self.players.len().wrapping_sub(1);
        let mut i = 0;
        while i < last && i < self.players.len() && result {
            if self.players[i].is_neutral == 0 {
                let mut j = i + 1;
                while j < self.players.len() && result {
                    if self.players[j].is_neutral == 0 {
                        let d = self.players[i].position.distance_to_squared(self.players[j].position);
                        result = d >= MINIMUM_PLAYER_DISTANCE * MINIMUM_PLAYER_DISTANCE;
                    }
                    j += 1;
                }
            }
            i += 1;
        }
        result
    }

    /// `EERandomMap::MarkLine`: a wall line's tiles as land and claimed.
    fn mark_line(&self, host: &mut impl GameHost, start: Point, end: Point, tiles: &mut Vec<(i32, i32)>) {
        host.wall_tiles(start, end, tiles);
        for &(x, y) in tiles.iter() {
            if host.tile(x as u32, y as u32).is_some() {
                self.set_tile_value(x as u32, y as u32, TILE_LAND);
                self.claimed_tiles.set(x as u32, y as u32, 1);
            }
        }
    }

    /// `EERandomMap::MarkFeatures`: claims the cells of every player's start units and walls, and of every cliff tile.
    pub fn mark_features(&mut self, host: &mut impl GameHost) {
        let mut tiles = Vec::new();
        for p in self.players {
            if p.is_neutral != 0 {
                continue;
            }
            let (px, py) = (p.position.x, p.position.y);
            for f in self.features {
                let Some(entry) = self.unit_name(f.unit_type) else { continue };
                let y = floor(f.position.y + py) as u32;
                let x = floor(f.position.x + px) as u32;
                self.claim_area(x, y, entry.size);
            }
            for w in self.walls {
                let start = Point::new(w.start_x as f32 + px + 0.5, w.start_y as f32 + py + 0.5);
                let end = Point::new(w.end_x as f32 + px + 0.5, w.end_y as f32 + py + 0.5);
                self.mark_line(host, start, end, &mut tiles);
            }
        }
        // the C++ walks the grid with float counters (exact: every value is a small integer)
        let mut x = 0.0f32;
        while x < self.s.grid_size as f32 {
            let mut y = 0.0f32;
            while y < self.s.grid_size as f32 {
                let (tx, ty) = (floor(x) as u32, floor(y) as u32);
                if host.tile(tx, ty).is_some_and(|t| t.terrain_type == TERRAIN_CLIFF) {
                    self.claimed_tiles.set(tx, ty, 1);
                }
                y += 1.0;
            }
            x += 1.0;
        }
    }

    /// `EERMGetElevation`: a terrain's texture index for a height in elevation units (0 to 30).
    fn elevation_index(height: f32) -> usize {
        let index = floor_unsigned(floor(height) as f32 - ELEVATION_OFFSET);
        index.min(30) as usize
    }

    /// `EERandomMap::PlaceTerrainUnit`: by the terrain's chance, one of its ambient units on an unclaimed cell away
    /// from the edge, owned by nature.
    fn place_terrain_unit(
        &mut self,
        host: &mut impl GameHost,
        x: u32,
        y: u32,
        texture: i32,
        info: EeRmapGameTerrainInfo,
    ) {
        // "Age of AI" shapes its own terrain and places its own resources. The borrowed generator's ambient list can
        // hold buildings (space walls), which scattered the map with them.
        if self.aoi {
            return;
        }
        if !(info.unit_count > 0)
            || self.claimed_tiles.get(x, y) != 0
            || !(self.random.generate() <= info.ambient_chance as f32 * HEIGHT_EPSILON)
            || self.is_near_edge(x, y, if self.is_space_map() { 3 } else { 1 })
        {
            return;
        }
        let index = self.random_integers.generate_int(0, info.unit_count.wrapping_sub(1) as i32);
        let class = host.terrain_unit_class(texture, index as u32) as u32;
        if host.unit_class(class).is_some() {
            host.create_unit_at_tile(0, class, x as i32, y as i32, 0.0);
            self.claimed_tiles.set(x, y, 1);
        }
    }

    /// The terrain a tile's fractal value selects (`PaintTiles`): the first region holding the value, else the first
    /// region; `None` past the terrain list.
    fn region_terrain(&self, value: u32) -> Option<usize> {
        let count = self.terrains.len() as u32;
        let mut terrain = count;
        for r in self.terrain_regions {
            if value >= r.from as u32 && value <= r.to as u32 {
                terrain = r.terrain;
                break;
            }
        }
        if terrain == count && !self.terrain_regions.is_empty() {
            terrain = self.terrain_regions[0].terrain;
        }
        (terrain < count).then_some(terrain as usize)
    }

    fn paint_with(&mut self, host: &mut impl GameHost, x: u32, y: u32, texture: i32) {
        if let Some(info) = host.terrain(texture) {
            host.paint_terrain(x as i32, y as i32, texture);
            self.place_terrain_unit(host, x, y, texture, info);
        }
    }

    /// `EERandomMap::PaintTiles`: every land tile, then every water tile, painted with the terrain its fractal value
    /// (plus the cliff, Mars or band offset) selects by elevation, perhaps with that terrain's ambient unit.
    pub fn paint_tiles(&mut self, host: &mut impl GameHost) {
        let size = self.s.grid_size;
        let mut fractal = EeUtilFractal::new(size);
        fractal.compute(0.0, self.s.terrain_chaos, self.s.seed);
        let value_at = |x: u32, y: u32| lrintf(fractal.value(x, y) * 100.0).clamp(0, 99) as u32;
        let unit = self.s.tile_unit;
        for x in 0..size {
            for y in 0..size {
                let Some(tile) = host.tile(x, y) else { continue };
                // (the space cells keep the Space terrain `apply_heights` painted: the data's Space index, not the
                // engine's terrain type 12)
                if tile.height < 0.0
                    || tile.terrain_type == TERRAIN_SPACE
                    || (self.s.space_terrain >= 0 && tile.terrain_type == self.s.space_terrain)
                {
                    continue;
                }
                let mut value = value_at(x, y);
                let cell = self.tile_value(x, y);
                if cell >= TILE_CLIFF {
                    value = value.wrapping_add(((cell.wrapping_add(1) & 3) + 10).wrapping_mul(100));
                } else if self.s.map_characteristics & MAP_MARS == MAP_MARS {
                    value = value.wrapping_add(100);
                } else if self.s.map_characteristics & MAP_PLANETS == MAP_PLANETS {
                    let band = self.s.terrain_band_offset.wrapping_add(cell) % self.s.num_terrain_bands;
                    value = value.wrapping_add(band.wrapping_mul(100));
                }
                let Some(terrain) = self.region_terrain(value) else { continue };
                let texture = self.terrains[terrain].textures[Self::elevation_index(tile.height / unit)];
                self.paint_with(host, x, y, texture);
            }
        }
        for x in 0..size {
            for y in 0..size {
                let Some(tile) = host.tile(x, y) else { continue };
                if tile.height >= 0.0 {
                    continue;
                }
                let Some(terrain) = self.region_terrain(value_at(x, y)) else { continue };
                // the water tile's highest corner; one at or above the water line counts as one unit deep
                let mut highest = host.mesh_z(x, y);
                for (cx, cy) in [(x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                    let z = host.mesh_z(cx, cy);
                    if z > highest {
                        highest = z;
                    }
                }
                if highest >= 0.0 {
                    highest = -unit;
                }
                let texture = self.terrains[terrain].textures[Self::elevation_index(highest / unit)];
                self.paint_with(host, x, y, texture);
            }
        }
    }

    /// "Age of AI" map options from a text file, shaping the generator.
    /// The file is `Data/Random Map Scripts/AgeOfAI Options.txt` with one `key value` per line; absent file = defaults.
    /// Returns [layout, rotation, land, climate + 3 * climate_zones, rivers + 3 * lakes];
    /// defaults [0 (two continents), -1 (random rotation), 2 (land 1.0), 1 (temperate), 1 (normal rivers)].
    /// The layout is Grille's numbering (0 two, 1 one, 2 old/new world, 3 donut, 4 archipelago, 5 land, 6 lakes,
    /// 7 planets, 8 new planet; 7 and 8 are used only on the game's space maps and fall back otherwise).
    pub(crate) fn aoi_options(script_directory: &[u8]) -> [i32; 5] {
        let mut opts = [0i32, -1, 2, 1, 1];
        let mut path = script_directory.to_vec();
        if !path.ends_with(b"\\") && !path.ends_with(b"/") {
            path.push(b'\\');
        }
        path.extend_from_slice(b"AgeOfAI Options.txt\0");
        let forced = AOI_START_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed);
        let Some(text) = crate::rmap::object::read_text(&path) else {
            // (no options file: the defaults, and EE-SIM's start kind still applies)
            if forced >= 0 {
                let layout = if forced == 4 { 7 } else { 0 };
                opts[0] = layout + 54 * forced;
            }
            return opts;
        };
        let (mut climate, mut zones, mut rivers, mut lakes) = (1i32, 0i32, 1i32, 0i32);
        let (mut land, mut hills, mut oases) = (2i32, 0i32, 0i32);
        let (mut swamps, mut fjords) = (0i32, 0i32);
        let (mut layout, mut start_resources) = (0i32, -1i32);
        let mut erosion = 0i32;
        let mut start_citizens = 0i32;
        let mut nomads = 0i32;
        let mut start_kind = -1i32;
        for line in text.split(|&c| c == b'\n') {
            // a comment starts at ; or #, a key and value are split on spaces, tabs and =
            let line = line.iter().copied().take_while(|&c| c != b'\r' && c != b';' && c != b'#').collect::<Vec<u8>>();
            let mut it = line.split(|&c| c == b' ' || c == b'\t' || c == b'=').filter(|s| !s.is_empty());
            let Some(key) = it.next() else { continue };
            let Some(val) = it.next() else { continue };
            let value = std::str::from_utf8(val).ok().and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0);
            match key {
                b"layout" | b"map_layout" => layout = value.clamp(0, 8),
                b"start_resources" | b"map_start_resources" => {
                    start_resources = match val.to_ascii_lowercase().as_slice() {
                        b"none" => 0,
                        b"few" => 1,
                        b"normal" => 2,
                        b"many" => 3,
                        b"lots" => 4,
                        _ => value.clamp(0, 4),
                    }
                }
                b"rotation" | b"map_rotation" => opts[1] = value.clamp(-1, 3),
                b"land" | b"map_land" => land = value.clamp(0, 4),
                b"hills" | b"map_hills" => hills = value.clamp(0, 2),
                b"erosion" | b"map_erosion" => erosion = value.clamp(0, 2),
                b"climate" | b"map_climate" => climate = value.clamp(0, 2),
                b"climate_zones" | b"map_climate_zones" => {
                    zones = match val.to_ascii_lowercase().as_slice() {
                        b"north_south" | b"northsouth" | b"north-south" => 0,
                        b"poles" | b"polar" => 1,
                        b"mixed" => 2,
                        _ => value.clamp(0, 2),
                    }
                }
                b"rivers" | b"map_rivers" => rivers = value.clamp(0, 2),
                b"lakes" | b"map_lakes" => lakes = value.clamp(0, 2),
                b"oases" | b"map_oases" => oases = value.clamp(0, 2),
                b"swamps" | b"map_swamps" => swamps = value.clamp(0, 2),
                b"start_kind" | b"map_start" => {
                    start_kind = match val.to_ascii_lowercase().as_slice() {
                        b"capitol" => 0,
                        b"town" => 1,
                        b"nomad" | b"nomads" | b"settlement" => 2,
                        b"landfall" | b"sea" => 3,
                        b"planetfall" | b"space" => 4,
                        _ => value.clamp(0, 4),
                    }
                }
                b"start_nomads" | b"map_start_nomads" => {
                    nomads = match val.to_ascii_lowercase().as_slice() {
                        b"capitol" => 0,
                        b"nomad" | b"nomads" | b"settlement" => 1,
                        _ => value.clamp(0, 1),
                    }
                }
                b"start_citizens" | b"map_start_citizens" => {
                    start_citizens = match val.to_ascii_lowercase().as_slice() {
                        b"script" | b"ring" => 0,
                        b"crescent" => 1,
                        _ => value.clamp(0, 1),
                    }
                }
                b"fjords" | b"map_fjords" => fjords = value.clamp(0, 2),
                _ => {}
            }
        }
        if start_kind < 0 {
            start_kind = if nomads != 0 { 2 } else { 0 };
        }
        if forced >= 0 {
            start_kind = forced;
            // EE-SIM's planetfall (--map-start 4) needs a space map: the planets layout when the file has none
            if forced == 4 && layout == 0 {
                layout = 7;
            }
        }
        opts[0] = layout + 9 * (start_resources + 1) + 54 * start_kind;
        opts[2] = land + 5 * (hills + 3 * erosion);
        opts[3] = climate + 3 * zones + 9 * swamps + 27 * start_citizens + 81 * nomads;
        opts[4] = rivers + 3 * lakes + 9 * oases + 27 * fjords;
        #[cfg(not(test))]
        crate::rmap::object::debug_out(&format!(
            "Age of AI map options: layout {} rotation {} land {} climate {} zones {} rivers {} lakes {} hills {} erosion {} oases {} swamps {} fjords {} start_resources {} start_citizens {} start_nomads {} start_kind {}\n",
            layout, opts[1], land, climate, zones, rivers, lakes, hills, erosion, oases, swamps, fjords, start_resources, start_citizens, nomads, start_kind
        ));
        opts
    }

    /// "Age of AI": the biomes, a 9-biome map (3 temperature bands x 3 moisture bands) painted over the land. The
    /// latitude runs from cold in the north to hot in the south, the noise breaks the bands up and the climate
    /// option biases the temperature. It runs after `PaintTiles` (its fractal terrain) and before the resources
    /// paint their own ground.
    pub fn aoi_biomes(&self, host: &mut impl GameHost, biome_tex: &[Vec<i32>], opts: [i32; 5]) {
        let extent = self.s.maximum_y;
        if extent < 16 {
            return;
        }
        let e = extent as f32;
        let seed = self.s.seed;
        // two smooth noises, one value per 8 cells: the temperature and the moisture
        let dim = (((extent / 8) | 1).next_power_of_two()).max(4);
        let mut temperature = EeUtilFractal::new(dim);
        temperature.compute(0.5, 1.0, seed ^ 0xA01F_0002);
        let mut moisture = EeUtilFractal::new(dim);
        moisture.compute(0.5, 1.0, seed ^ 0xA01F_0003);
        let noise_scale = dim as f32 / e;
        let (climate, zones) = crate::rmap::generator::aoi_climate(opts);
        let climate = match climate {
            0 => -0.18,
            2 => 0.18,
            _ => 0.0,
        };
        for x in 0..=extent {
            for y in 0..=extent {
                let Some(tile) = host.tile(x, y) else { continue };
                if tile.height < 0.0 || tile.terrain_type == TERRAIN_SPACE {
                    continue;
                }
                let north_south = 1.0 - y as f32 / e;
                // the poles: hot at the equator and cold at both ends; the mixed zones are half way between
                let poles = 1.0 - (2.0 * y as f32 / e - 1.0).abs();
                let base = match zones {
                    1 => poles,
                    2 => 0.5 * (north_south + poles),
                    _ => north_south,
                };
                let t = (base
                    + (aoi_noise(&temperature, dim, x as f32 * noise_scale, y as f32 * noise_scale) - 0.5) * 0.5
                    + climate)
                    .clamp(0.0, 1.0);
                let m = (aoi_noise(&moisture, dim, x as f32 * noise_scale, y as f32 * noise_scale) * 1.3 - 0.15)
                    .clamp(0.0, 1.0);
                let temp_band = if t < 0.34 {
                    0
                } else if t < 0.68 {
                    1
                } else {
                    2
                };
                let moist_band = if m < 0.34 {
                    0
                } else if m < 0.68 {
                    1
                } else {
                    2
                };
                // ice desert, tundra, taiga, steppe, grassland, woodland, desert, savanna, tropics
                if let Some(texs) = biome_tex.get(temp_band * 3 + moist_band) {
                    if texs.is_empty() {
                        continue;
                    }
                    // the plain texture half the time, else one of the biome's other ground textures
                    let tex = if texs.len() == 1 {
                        texs[0]
                    } else {
                        let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ seed;
                        h ^= h >> 16;
                        h = h.wrapping_mul(0x7FEB_352D);
                        h ^= h >> 15;
                        h = h.wrapping_mul(0x846C_A68B);
                        h ^= h >> 16;
                        let f = (h >> 8) as f32 / 16_777_216.0;
                        if f < 0.5 {
                            texs[0]
                        } else {
                            // f in [0.5, 1) maps to the 1..len-1 other textures
                            let k = 1 + ((f * 2.0 - 1.0) * (texs.len() - 1) as f32) as usize;
                            texs[k.min(texs.len() - 1)]
                        }
                    };
                    if tex >= 0 {
                        host.paint_terrain(x as i32, y as i32, tex);
                    }
                }
            }
        }
    }

    fn create_feature_unit(&self, host: &mut impl GameHost, owner: u32, class: u32, x: f32, y: f32, angle: f32) {
        let resource = host.create_unit_at_point(owner, class, x, y, angle);
        if let Some(texture) = self.resource_texture(resource) {
            if texture != -1 {
                host.paint_terrain(floor(x), floor(y), texture);
            }
        }
    }

    /// A free tile of `player`'s own land for a nomad start's citizen (upstream `mg_start_nomads`: anywhere on the
    /// start's landmass), or `None` when the search found none.
    fn nomad_spot(
        &mut self,
        host: &mut impl GameHost,
        player: u32,
        class_index: u32,
        px: f32,
        py: f32,
    ) -> Option<(f32, f32)> {
        let n = self.s.maximum_y;
        let range = (self.s.max_int_elevation.wrapping_sub(self.s.min_int_elevation)) as f32;
        let sea = if range > 0.0 { -(self.s.min_int_elevation as f32 / range) } else { 0.0 };
        for _ in 0..300 {
            let x = self.random_integers.generate_int(0, n as i32 - 1) as u32;
            let y = self.random_integers.generate_int(0, n as i32 - 1) as u32;
            // this player's own land (the value aoi_land wrote for a human/computer seat)
            if self.valid_tiles.get(x, y) == 0 || self.tiles.get(x, y) != player + 1 {
                continue;
            }
            // within reach of the start (the AI's first town is founded at a citizen): the start's own gentle land
            let (dx, dy) = (x as f32 - px, y as f32 - py);
            if dx * dx + dy * dy > 14.0 * 14.0 {
                continue;
            }
            // not water and no cliff: the tile's four corners close in height
            let (a, b) = (self.heights.get(x, y), self.heights.get(x + 1, y));
            let (c, d) = (self.heights.get(x, y + 1), self.heights.get(x + 1, y + 1));
            let (lo, hi) = (a.min(b).min(c).min(d), a.max(b).max(c).max(d));
            if lo < sea || hi - lo > 0.25 {
                continue;
            }
            if self.claimed_tiles.get(x, y) != 0 || !self.is_area_free(x, y, 1) {
                continue;
            }
            let Some(tile) = host.tile(x, y) else { continue };
            if host.is_edge_tile(x as i32, y as i32)
                || self.is_near_edge(x, y, 1)
                || !host.class_allows_terrain(class_index, tile.terrain_type)
            {
                continue;
            }
            self.claim_area(x, y, 1);
            return Some((x as f32 + 0.5, y as f32 + 0.5));
        }
        None
    }

    /// The water cells, 1 each: a tile the game painted deep or shallow water (`PaintTiles`' terrain; 1 and 10).
    fn water_cells(&self, host: &mut impl GameHost) -> Vec<u8> {
        // (the tiles' side: the height grid has one more row and column of mesh points)
        let n = self.s.grid_size;
        let mut water = vec![0u8; (n * n) as usize];
        for x in 0..n {
            for y in 0..n {
                let Some(tile) = host.tile(x, y) else { continue };
                if terrain_is_water(tile.terrain_type) {
                    water[(y * n + x) as usize] = 1;
                }
            }
        }
        water
    }

    /// The space cells, 1 each: a free tile painted the game's Space terrain (a planet's or a moon's seas are water
    /// terrain, not space).
    fn space_cells(&self, host: &mut impl GameHost) -> Vec<u8> {
        let n = self.s.grid_size;
        let mut space = vec![0u8; (n * n) as usize];
        for x in 0..n {
            for y in 0..n {
                if host.tile(x, y).is_none() || !self.is_tile_free(x, y) {
                    continue;
                }
                // (free cells are space and a planet's seas; the ship's distance off the land picks the open space
                // farthest from every planet - a planet sea is never that far)
                space[(y * n + x) as usize] = 1;
            }
        }
        space
    }

    /// Tiles off the nearest land over the water, 8 ways (`mg_land_dist`): 0 on land, the distance off it on water
    /// (255 past 254).
    fn land_distances(&self, water: &[u8]) -> Vec<u8> {
        let n = self.s.grid_size as i32;
        let mut d = vec![0u8; (n * n) as usize];
        let mut queue: std::collections::VecDeque<i32> = std::collections::VecDeque::new();
        for i in 0..(n * n) {
            if water[i as usize] != 0 {
                d[i as usize] = 255;
            } else {
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            let (x, y) = (i % n, i / n);
            let di = d[i as usize];
            for k in 0..9 {
                let (tx, ty) = (x + k % 3 - 1, y + k / 3 - 1);
                if tx < 0 || ty < 0 || tx >= n || ty >= n {
                    continue;
                }
                let t = ty * n + tx;
                if d[t as usize] <= di + 1 || di >= 254 {
                    continue;
                }
                d[t as usize] = di + 1;
                queue.push_back(t);
            }
        }
        d
    }

    /// The starts' ships' water (`mg_start_ships`), per `self.players`' entry: the tile of that player's own water
    /// the common distance off the land nearest its start, from deep water (all corners below the sea) when the map
    /// has it, else any.
    fn landfall_ships(&self, host: &mut impl GameHost, space: bool) -> Vec<Option<(i32, i32)>> {
        let n = self.s.grid_size as i32;
        let mut out = vec![None; self.players.len()];
        let seats: Vec<usize> =
            self.players.iter().enumerate().filter(|(_, p)| p.is_neutral == 0).map(|(i, _)| i).collect();
        if seats.is_empty() {
            return out;
        }
        // (planetfall: the space cells are the water, the planets and moons the land; sea: deep water, terrain 1)
        let (deep, all) = if space {
            let space_cells = self.space_cells(host);
            let all = self.land_distances(&space_cells);
            (space_cells, all)
        } else {
            let mut deep = vec![0u8; (n * n) as usize];
            for x in 0..n {
                for y in 0..n {
                    if host.tile(x as u32, y as u32).is_some_and(|t| t.terrain_type == TERRAIN_DEEP_WATER) {
                        deep[(y * n + x) as usize] = 1;
                    }
                }
            }
            let all = self.land_distances(&self.water_cells(host));
            (deep, all)
        };
        if space {
            // A planetfall ship starts in the space nearest its planet (1-3 tiles off the coast): the AI's landing
            // and the space region's landfall are both short-range.
            let mut placed: Vec<(i32, i32)> = Vec::new();
            for &p in &seats {
                let (sx, sy) = (self.players[p].position.x as i32, self.players[p].position.y as i32);
                let mut best = None;
                let mut score = (i64::MAX, i64::MAX);
                for i in 0..(n * n) as usize {
                    if deep[i] == 0 || all[i] == 0 || all[i] == 255 {
                        continue;
                    }
                    let (x, y) = ((i as i32) % n, (i as i32) / n);
                    let mut own = seats[0];
                    let mut od = -1i64;
                    for &o in &seats {
                        let (ox, oy) = (self.players[o].position.x as i32, self.players[o].position.y as i32);
                        let q = i64::from(x - ox) * i64::from(x - ox) + i64::from(y - oy) * i64::from(y - oy);
                        if od < 0 || q < od {
                            od = q;
                            own = o;
                        }
                    }
                    if own != p || placed.contains(&(x, y)) {
                        continue;
                    }
                    let q = i64::from(x - sx) * i64::from(x - sx) + i64::from(y - sy) * i64::from(y - sy);
                    let s = (i64::from(all[i]), q);
                    if s < score {
                        score = s;
                        best = Some((x, y));
                    }
                }
                if let Some(at) = best {
                    placed.push(at);
                    out[p] = Some(at);
                }
            }
            return out;
        }
        for use_deep in [true, false] {
            let water = if use_deep { &deep } else { &all };
            let usable: Vec<u8> = water
                .iter()
                .enumerate()
                .map(|(i, _)| u8::from(water[i] != 0 && all[i] != 0 && all[i] != 255))
                .collect();
            if !usable.iter().any(|&v| v != 0) {
                continue;
            }
            // each player's own water: nearer its start than any other's; and its deepest
            let mut deepest = vec![0u8; self.players.len()];
            let mut any = 0u8;
            for i in 0..(n * n) as usize {
                if usable[i] == 0 {
                    continue;
                }
                let (x, y) = ((i as i32) % n, (i as i32) / n);
                let mut own = seats[0];
                let mut od = -1i64;
                for &p in &seats {
                    let (sx, sy) = (self.players[p].position.x as i32, self.players[p].position.y as i32);
                    let q = i64::from(x - sx) * i64::from(x - sx) + i64::from(y - sy) * i64::from(y - sy);
                    if od < 0 || q < od {
                        od = q;
                        own = p;
                    }
                }
                deepest[own] = deepest[own].max(all[i]);
                any = any.max(all[i]);
            }
            if any == 0 {
                continue;
            }
            let mut d = 255u8;
            for &p in &seats {
                let got = if deepest[p] > 0 { deepest[p] } else { any };
                d = d.min(got);
            }
            if d == 0 {
                continue;
            }
            // each player's tile at d nearest its start (its own water; else any, 8 tiles from the others)
            let mut done = true;
            let mut placed: Vec<(i32, i32)> = Vec::new();
            for &p in &seats {
                let (sx, sy) = (self.players[p].position.x as i32, self.players[p].position.y as i32);
                let own_water = deepest[p] > 0;
                let mut best = None;
                let mut best_d = i64::MAX;
                for i in 0..(n * n) as usize {
                    if usable[i] == 0 || all[i] != d {
                        continue;
                    }
                    let (x, y) = ((i as i32) % n, (i as i32) / n);
                    if own_water {
                        let mut own = seats[0];
                        let mut od = -1i64;
                        for &o in &seats {
                            let (ox, oy) = (self.players[o].position.x as i32, self.players[o].position.y as i32);
                            let q = i64::from(x - ox) * i64::from(x - ox) + i64::from(y - oy) * i64::from(y - oy);
                            if od < 0 || q < od {
                                od = q;
                                own = o;
                            }
                        }
                        if own != p {
                            continue;
                        }
                    } else if placed.iter().any(|&(ox, oy)| {
                        let dx = i64::from(x - ox);
                        let dy = i64::from(y - oy);
                        dx * dx + dy * dy < 8 * 8
                    }) {
                        continue;
                    }
                    let q = i64::from(x - sx) * i64::from(x - sx) + i64::from(y - sy) * i64::from(y - sy);
                    if q < best_d {
                        best_d = q;
                        best = Some((x, y));
                    }
                }
                let Some(at) = best else {
                    done = false;
                    break;
                };
                out[p] = Some(at);
                placed.push(at);
            }
            if done {
                return out;
            }
            out.iter_mut().for_each(|o| *o = None);
        }
        out
    }

    /// Another ship's water beside a start's (`mg_ship_beside`): the nearest water within 12 tiles that is 2 tiles
    /// from the ships already there.
    fn water_beside(&self, water: &[u8], x: i32, y: i32, ships: &[(i32, i32)]) -> Option<(i32, i32)> {
        let n = self.s.grid_size as i32;
        let mut best = None;
        let mut best_d = i64::MAX;
        for dy in -12..=12 {
            for dx in -12..=12 {
                let (tx, ty) = (x + dx, y + dy);
                let d2 = i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy);
                if tx < 0 || ty < 0 || tx >= n || ty >= n || d2 >= best_d {
                    continue;
                }
                if water[(ty * n + tx) as usize] == 0 {
                    continue;
                }
                if ships.iter().any(|&(ox, oy)| {
                    let (ux, uy) = (tx - ox, ty - oy);
                    ux * ux + uy * uy < 4
                }) {
                    continue;
                }
                best_d = d2;
                best = Some((tx, ty));
            }
        }
        best
    }

    /// The landfall transport of the game's start epoch (`mg_start_ship`): the six transports of the game, the raft
    /// before the Stone Age too.
    fn landfall_ship_class(&self) -> Option<u32> {
        const NAMES: [&[u8]; 6] = [
            b"s02_stone_transport",
            b"s03_copper_transport",
            b"s04_bronze_transport",
            b"s08_imperial_transport",
            b"s10_atomic_age_transport",
            b"s13_gargantua_transport",
        ];
        const EPOCH: [i32; 6] = [2, 3, 4, 8, 10, 13];
        let mut best = None;
        for k in 0..NAMES.len() {
            if k > 0 && self.s.start_epoch < EPOCH[k] {
                continue;
            }
            let id = crate::ai::names_db::class_by_name(NAMES[k]);
            if id >= 0 {
                best = Some(id as u32);
            }
        }
        best
    }

    /// A start unit at the point: `CreateUnitAtPoint` (the mapgen's create; the safe point puts a ship on its tile).
    fn place_at(host: &mut impl GameHost, player: u32, class: u32, x: f32, y: f32) -> u64 {
        host.create_unit_at_point_handle(player, class, x, y, 0.0)
    }

    /// The landfall start (`mg_start_aboard`): no Capitol; a transport of the player's epoch on its own water (another
    /// beside when one is full), the citizens on its tile, listed for the boarding once the map is made.
    fn place_landfall(&mut self, host: &mut impl GameHost, ships: &[Option<(i32, i32)>], space: bool) {
        let ship_class: i32 = if space {
            crate::ai::names_db::class_by_name(b"sp15_space_transport") as i32
        } else {
            self.landfall_ship_class().map_or(-1, |c| c as i32)
        };
        if ship_class < 0 {
            return;
        }
        let ship_class = ship_class as u32;
        let citizen = crate::ai::names_db::class_by_name(b"citizen");
        let female = crate::ai::names_db::class_by_name(b"female_citizen");
        if citizen < 0 {
            return;
        }
        let capacity = host.unit_class(ship_class).map_or(0, |c| c.transport_capacity).max(1);
        let water = if space { self.space_cells(host) } else { self.water_cells(host) };
        for (i, p) in self.players.iter().enumerate() {
            if p.is_neutral != 0 {
                continue;
            }
            let Some((sx, sy)) = ships.get(i).copied().flatten() else { continue };
            let want = host.max_starting_citizens(p.index).max(0);
            let mut taken: Vec<(i32, i32)> = vec![(sx, sy)];
            let mut at = (sx, sy);
            let mut room = 0i32;
            for k in 0..want {
                let class = if k % 2 == 1 && female >= 0 { female } else { citizen };
                if room < 1 {
                    if k > 0 {
                        let Some(next) = self.water_beside(&water, sx, sy, &taken) else { break };
                        taken.push(next);
                        at = next;
                    }
                    let (x, y) = (at.0 as f32 + 0.5, at.1 as f32 + 0.5);
                    // a space transport cannot be made while the map is made (its space regions are not ready):
                    // the safe point makes it (start_board::place_ships), as upstream's planetfall does
                    if !space {
                        Self::place_at(host, p.index, ship_class, x, y);
                    }
                    crate::units::start_board::enqueue(p.index, ship_class, at.0, at.1);
                    room = capacity;
                }
                let (x, y) = (at.0 as f32 + 0.5, at.1 as f32 + 0.5);
                Self::place_at(host, p.index, class as u32, x, y);
                room -= 1;
            }
        }
    }

    /// A free low corner near (cx, cy) for a building of `class` and `size` tiles a side (`radius` tiles out): the
    /// footprint on the player's land, clear of the map's edge, of another building and of a mine or a tree.
    fn town_spot(
        &self,
        host: &mut impl GameHost,
        class: u32,
        size: u32,
        cx: i32,
        cy: i32,
        radius: i32,
    ) -> Option<(i32, i32)> {
        let mut best = None;
        let mut bd = i64::MAX;
        for y in (cy - radius)..=(cy + radius) {
            for x in (cx - radius)..=(cx + radius) {
                let dx = i64::from(x - cx);
                let dy = i64::from(y - cy);
                let d = dx * dx + dy * dy;
                if d > i64::from(radius) * i64::from(radius) || (best.is_some() && d >= bd) {
                    continue;
                }
                if self.town_fits_at(host, class, x, y, size) {
                    best = Some((x, y));
                    bd = d;
                }
            }
        }
        best
    }

    /// Whether a building of `class` and `size` tiles a side may stand with its low corner at (x, y): its footprint
    /// on the player's land, clear of the edge, another building and a mine or a tree.
    fn town_fits_at(&self, host: &mut impl GameHost, class: u32, x: i32, y: i32, size: u32) -> bool {
        let n = self.s.grid_size as i32;
        for ty in 0..size as i32 {
            for tx in 0..size as i32 {
                let (px, py) = (x + tx, y + ty);
                if px < 0 || py < 0 || px >= n || py >= n {
                    return false;
                }
                let (ux, uy) = (px as u32, py as u32);
                let Some(tile) = host.tile(ux, uy) else { return false };
                if host.is_edge_tile(px, py)
                    || self.is_near_edge(ux, uy, 1)
                    || !host.class_allows_terrain(class, tile.terrain_type)
                    || !self.is_area_free(ux, uy, 1)
                {
                    return false;
                }
                // (a mine or a tree of the map's: its object is made after the features)
                if self.objects.iter().any(|o| floor(o.location.x) == px && floor(o.location.y) == py) {
                    return false;
                }
            }
        }
        true
    }

    /// A town building of the data `name` with its low corner at (x, y), when its epoch has it and the footprint is
    /// free; claimed and listed for the safe point. Returns its low corner.
    fn town_build_at(
        &mut self,
        host: &mut impl GameHost,
        player: u32,
        name: &[u8],
        x: i32,
        y: i32,
    ) -> Option<(i32, i32)> {
        let id = crate::ai::names_db::class_by_name(name);
        if id < 0 {
            return None;
        }
        let class = id as u32;
        let c = host.unit_class(class)?;
        if c.epoch > self.s.start_epoch.max(0) {
            return None;
        }
        let size = c.tile_size.max(1) as u32;
        if !self.town_fits_at(host, class, x, y, size) {
            return None;
        }
        self.claim_area(x as u32, y as u32, size);
        crate::units::town_place::enqueue(player, class, x as f32 + size as f32 * 0.5, y as f32 + size as f32 * 0.5);
        Some((x, y))
    }

    /// A town building of the data `name` near (cx, cy): the class by its name, left out when the data has none or
    /// the start epoch has not got it; the nearest spot, claimed, made through the game's create (which levels its
    /// ground). Returns the building's low corner.
    fn town_build(
        &mut self,
        host: &mut impl GameHost,
        player: u32,
        name: &[u8],
        cx: i32,
        cy: i32,
        radius: i32,
    ) -> Option<(i32, i32)> {
        let id = crate::ai::names_db::class_by_name(name);
        if id < 0 {
            return None;
        }
        let class = id as u32;
        let c = host.unit_class(class)?;
        if c.epoch > self.s.start_epoch.max(0) {
            return None;
        }
        let size = c.tile_size.max(1) as u32;
        let (x, y) = self.town_spot(host, class, size, cx, cy, radius)?;
        self.town_build_at(host, player, name, x, y)
    }

    /// The start's mines (gold, iron, stone) within `radius` of the Capitol, nearest first.
    fn start_mines(&self, cx: i32, cy: i32, radius: i32) -> Vec<(i32, i32)> {
        let mut mines: Vec<(i64, i32, i32)> = self
            .objects
            .iter()
            .filter(|o| matches!(o.kind, 0 | 1 | 6))
            .map(|o| (floor(o.location.x), floor(o.location.y)))
            .filter_map(|(x, y)| {
                let (dx, dy) = (i64::from(x - cx), i64::from(y - cy));
                let d = dx * dx + dy * dy;
                (d <= i64::from(radius) * i64::from(radius)).then_some((d, x, y))
            })
            .collect();
        mines.sort();
        mines.into_iter().map(|(_, x, y)| (x, y)).collect()
    }

    /// The guard tower of the game's start epoch (`b_guard_tower_paleo` before the Copper Age).
    fn town_tower(&self) -> &'static [u8] {
        if self.s.start_epoch >= 4 {
            b"b_guard_tower_middle"
        } else if self.s.start_epoch >= 3 {
            b"b_guard_tower_bronze"
        } else if self.s.start_epoch >= 2 {
            b"b_guard_tower_copper"
        } else {
            b"b_guard_tower_paleo"
        }
    }

    /// THE SILO (`mg_start_town`): a granary in the middle cell of a 3x3 block of cells, a farm in each other cell -
    /// a 6x6 block, the farms 2 tiles apart. A farm with no room is left out; fewer than four places loose farms.
    fn place_silo(&mut self, host: &mut impl GameHost, player: u32, cx: i32, cy: i32) {
        let Some((gx, gy)) = self.town_build(host, player, b"b_granary", cx, cy, 22) else {
            for _ in 0..6 {
                self.town_build(host, player, b"b_farm", cx, cy, 16);
            }
            return;
        };
        let mut farms = 0;
        for (dx, dy) in [(-2, -2), (0, -2), (2, -2), (-2, 0), (2, 0), (-2, 2), (0, 2), (2, 2)] {
            if self.town_build_at(host, player, b"b_farm", gx + dx, gy + dy).is_some() {
                farms += 1;
            }
        }
        for _ in farms..4 {
            self.town_build(host, player, b"b_farm", gx, gy, 12);
        }
    }

    /// A Settlement and two towers of the epoch's line at every start mine within 20 tiles (`mg_start_town`): a mine
    /// within 5 tiles of a Settlement already laid shares it. None near: the town's own drop site, with its towers.
    fn place_mines(&mut self, host: &mut impl GameHost, player: u32, cx: i32, cy: i32) {
        let mut sites: Vec<(i32, i32)> = Vec::new();
        for (mx, my) in self.start_mines(cx, cy, 20) {
            if sites.len() >= 16 {
                break;
            }
            if sites.iter().any(|(sx, sy)| (mx - sx).abs() <= 5 && (my - sy).abs() <= 5) {
                continue;
            }
            let Some((sx, sy)) = self.town_build(host, player, b"b_settlement", mx, my, 10) else { continue };
            sites.push((sx, sy));
            let tower = self.town_tower();
            self.town_build(host, player, tower, sx, sy, 3);
            self.town_build(host, player, tower, sx, sy, 3);
        }
        if sites.is_empty() {
            if let Some((sx, sy)) = self.town_build(host, player, b"b_settlement", cx, cy, 20) {
                let tower = self.town_tower();
                self.town_build(host, player, tower, sx, sy, 3);
                self.town_build(host, player, tower, sx, sy, 3);
            }
        }
    }

    /// The TOWN start (`mg_start_town`, the first part): round the borrowed script's Capitol a granary and its farms,
    /// one of each production building the start epoch has, a Settlement by the nearest mine (or the town's own drop
    /// site) with two towers of its epoch's line, the Temple, Hospital and University and the Houses. Each building on
    /// free land within reach of the Capitol; one the town has no room for is left out, as upstream's. The citizens
    /// are the feature loop's (the Capitol's crescent).
    fn place_town(&mut self, host: &mut impl GameHost, player: u32, px: f32, py: f32) {
        let (cx, cy) = (floor(px), floor(py));
        // EE-SIM: a start's town stopped after a part (a bisect of the mapgen; unset: the whole town)
        // the Capitol comes from the borrowed script's start (the feature loop); reserve its 2x2 so the town's buildings
        // keep off it
        self.claim_area(cx as u32, cy as u32, 2);
        self.place_silo(host, player, cx, cy);
        self.place_mines(host, player, cx, cy);
        for name in [
            &b"b_barracks"[..],
            b"b_archery_range",
            b"b_stable",
            b"b_siege_factory",
            b"b_temple",
            b"b_hospital",
            b"b_university",
        ] {
            self.town_build(host, player, name, cx, cy, 16);
        }
        for _ in 0..6 {
            self.town_build(host, player, b"b_house", cx, cy, 10);
        }
    }

    /// `EERandomMap::PlaceFeatures`: each player's start units (citizens up to the player's limit, ring units on
    /// random free tiles) and walls, then the herds, owned by nature.
    pub fn place_features(&mut self, host: &mut impl GameHost) {
        let class_count = host.unit_class_count();
        // "Age of AI": the start kind (upstream map_start): capitol, nomads or landfall (a transport of the start
        // epoch off the start's water); the crescent round the Capitol replaces the borrowed script's ring
        let start_kind = if self.aoi { crate::rmap::generator::aoi_start_kind(self.aoi_opts) } else { 0 };
        let crescent = self.aoi && start_kind != 2 && crate::rmap::generator::aoi_citizens_opt(self.aoi_opts) > 0;
        let nomads = self.aoi && start_kind == 2;
        let landfall = self.aoi && start_kind == 3 && !self.is_space_map();
        let planetfall = self.aoi && start_kind == 4 && self.is_space_map();
        let ships = if landfall {
            self.landfall_ships(host, false)
        } else if planetfall {
            self.landfall_ships(host, true)
        } else {
            Vec::new()
        };
        let aboard = ships.iter().any(|s| s.is_some());
        let town = self.aoi && start_kind == 1;
        if aboard {
            self.place_landfall(host, &ships, planetfall);
        }
        for p in self.players {
            if p.is_neutral != 0 {
                continue;
            }
            let (px, py) = (p.position.x, p.position.y);
            let player = p.index;
            // the TOWN start's town (the script's Capitol and citizens still go through the feature loop below)
            if town {
                self.place_town(host, player, px, py);
            }
            let citizen_limit = host.max_starting_citizens(player) as u32;
            let mut citizens = 0u32;
            for f in self.features {
                let Some(entry) = self.unit_name(f.unit_type) else { continue };
                if f.is_herd != 0 || entry.unit_class as u32 >= class_count {
                    continue;
                }
                // a landfall/planetfall start is its ships and their citizens (upstream mg_start_aboard): no script
                // units
                if aboard && f.is_herd == 0 {
                    continue;
                }
                let class_index = entry.unit_class as u32;
                let mut class = host.unit_class(class_index);
                let is_citizen = class.is_some_and(|c| c.is_land_citizen != 0);
                if is_citizen {
                    citizens += 1;
                    if citizens > citizen_limit {
                        class = None;
                    }
                }
                let Some(class) = class else { continue };
                // a nomad start has no Capitol: the citizens are its start (upstream mg_start_nomads)
                if nomads && !is_citizen && class.tile_size > 1 {
                    continue;
                }
                let (mut x, mut y) = (0.0f32, 0.0f32);
                let mut at_slot = false;
                if nomads && is_citizen {
                    if let Some((nx, ny)) = self.nomad_spot(host, player, class_index, px, py) {
                        x = nx;
                        y = ny;
                        at_slot = true;
                    }
                }
                if !at_slot && crescent && f.in_ring != 0 && is_citizen {
                    // the crescent: the slot's tile, when it is free (else the ring's own search below)
                    let slot = crate::rmap::generator::aoi_start_slot(px, py, (citizens - 1) as usize);
                    let (tx, ty) = (floor(slot.x), floor(slot.y));
                    let size = class.tile_size as u32;
                    if host.tile(tx as u32, ty as u32).is_some_and(|tile| {
                        !host.is_edge_tile(tx, ty)
                            && host.class_allows_terrain(class_index, tile.terrain_type)
                            && self.is_area_free(tx as u32, ty as u32, size)
                            && !self.is_near_edge(tx as u32, ty as u32, 1)
                    }) {
                        self.claim_area(tx as u32, ty as u32, size);
                        x = tx as f32 + 0.5;
                        y = ty as f32 + 0.5;
                        at_slot = true;
                    }
                }
                if !at_slot {
                    if f.in_ring == 0 {
                        x = f.position.x + px;
                        y = f.position.y + py;
                    } else {
                        x = 0.0;
                        let mut tries = 0u32;
                        y = 0.0;
                        if tries < self.s.max_loop_count {
                            let range = f.position.y - f.position.x;
                            loop {
                                let angle = self.random.generate() * 6.2831855 - 3.1415927;
                                let radius = self.random.generate() * range + f.position.x;
                                x = um_cos(angle) * radius + px;
                                y = um_sin(angle) * radius + py;
                                let tx = floor(x);
                                let ty = floor(y);
                                let size = class.tile_size as u32;
                                if let Some(tile) = host.tile(tx as u32, ty as u32) {
                                    if !host.is_edge_tile(tx, ty)
                                        && host.class_allows_terrain(class_index, tile.terrain_type)
                                        && self.is_area_free(tx as u32, ty as u32, size)
                                        && !self.is_near_edge(tx as u32, ty as u32, 1)
                                    {
                                        self.claim_area(tx as u32, ty as u32, size);
                                        x = tx as f32 + 0.5;
                                        y = ty as f32 + 0.5;
                                        break;
                                    }
                                }
                                tries += 1;
                                if tries >= self.s.max_loop_count {
                                    break;
                                }
                            }
                        }
                        if tries == self.s.max_loop_count {
                            x = -1.0;
                            y = -1.0;
                        }
                    }
                }
                if host.tile(floor(x) as u32, floor(y) as u32).is_none() || host.is_edge_tile(floor(x), floor(y)) {
                    continue;
                }
                let owner = if f.is_world_unit != 0 { 0 } else { player };
                self.create_feature_unit(host, owner, class_index, x, y, f.angle);
            }
            // the borrowed script's start walls are placed on a normal "Age of AI" map; on a space map they can
            // be space walls (buildings), so they are skipped there; a landfall start has no town
            if !town && !aboard && (!self.aoi || !self.is_space_map()) {
                for w in self.walls {
                    let Some(entry) = self.unit_name(w.unit_type) else { continue };
                    if entry.unit_class as u32 >= class_count {
                        continue;
                    }
                    let class_index = entry.unit_class as u32;
                    if !host.unit_class(class_index).is_some_and(|c| c.is_wall != 0) {
                        continue;
                    }
                    let (fx, fy) = (floor(px), floor(py));
                    let start =
                        Point::new(fx.wrapping_add(w.start_x) as f32 + 0.5, fy.wrapping_add(w.start_y) as f32 + 0.5);
                    let end = Point::new(fx.wrapping_add(w.end_x) as f32 + 0.5, fy.wrapping_add(w.end_y) as f32 + 0.5);
                    host.place_wall(class_index, start, end, player);
                }
            }
        }
        for f in self.features {
            let Some(entry) = self.unit_name(f.unit_type) else { continue };
            if f.is_herd != 1 || entry.unit_class as u32 >= class_count {
                continue;
            }
            let class_index = entry.unit_class as u32;
            if host.unit_class(class_index).is_none() {
                continue;
            }
            let (tx, ty) = (floor(f.position.x), floor(f.position.y));
            if host.tile(tx as u32, ty as u32).is_none() || host.is_edge_tile(tx, ty) {
                continue;
            }
            self.create_feature_unit(host, 0, class_index, f.position.x, f.position.y, f.angle);
        }
    }

    /// `EERandomMap::Fn288426`: the generator's resource objects (stone, gold, trees, food, animals, fish, iron) as
    /// nature's units, with their resource terrain painted under them.
    pub fn place_objects(&mut self, host: &mut impl GameHost) {
        let class_count = host.unit_class_count();
        for o in self.objects {
            let mut random_heading = false;
            let class: u32;
            let kind_texture = || self.s.resource_terrain_texture[o.kind as usize];
            let texture = match o.kind {
                0 => {
                    class = 0x26;
                    kind_texture()
                }
                1 => {
                    class = 0x32;
                    kind_texture()
                }
                2 => {
                    let forest = self.forests[o.object_type as usize];
                    let types =
                        &self.forest_tree_types[forest.tree_types_start as usize..][..forest.tree_types_len as usize];
                    let index = self.random_integers.generate_int(0, (types.len() as u32).wrapping_sub(1) as i32);
                    class = self.unit_names[types[index as usize] as usize].unit_class as u32;
                    forest.terrain_texture
                }
                3 => {
                    class = 0x37;
                    kind_texture()
                }
                4 => {
                    if !self.available_animals.is_empty() {
                        let last = (self.available_animals.len() as u32).wrapping_sub(1) as i32;
                        let index = self.random_integers.generate_int(0, last);
                        class = self.unit_names[self.available_animals[index as usize] as usize].unit_class as u32;
                        random_heading = true;
                    } else {
                        class = 0;
                    }
                    -1
                }
                5 => {
                    class = 0x13b;
                    -1
                }
                6 => {
                    class = 0xe0;
                    kind_texture()
                }
                _ => continue,
            };
            if class == 0 || class >= class_count {
                continue;
            }
            let x = floor(o.location.x) as u32;
            let y = floor(o.location.y) as u32;
            if host.unit_class(class).is_none() {
                continue;
            }
            match host.tile(x, y) {
                Some(t) if t.terrain_type != TERRAIN_CLIFF => {}
                _ => continue,
            }
            let heading = if random_heading { self.random.generate() * 6.2831855 - 3.1415927 } else { 3.1415927 };
            host.create_unit_at_tile(0, class, x as i32, y as i32, heading);
            // the tile as it is after the unit went on it
            let terrain_type = host.tile(x, y).map_or(TERRAIN_SPACE, |t| t.terrain_type);
            if texture != -1 && terrain_type != TERRAIN_SPACE && self.tile_value(x, y) < TILE_CLIFF {
                host.paint_terrain(x as i32, y as i32, texture);
            }
        }
    }
}

/// `EERandomMap::CreateGrids`' grid size: the power of two (64 to 1024) above twice the map's larger side; a map past
/// it keeps `current` (the C++ assigns nothing then).
pub fn grid_size(height: u32, width: u32, current: u32) -> u32 {
    let mut size = height.wrapping_mul(2);
    let other = width.wrapping_mul(2);
    if other > size {
        size = other;
    }
    match size {
        s if s < 0x40 => 0x40,
        s if s < 0x80 => 0x80,
        s if s < 0x100 => 0x100,
        s if s < 0x200 => 0x200,
        s if s < 0x400 => 0x400,
        _ => current,
    }
}

/// The rings `CreateGrids` sets up, and the half map size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeRmapGameRings {
    pub half_map_size: f32,
    pub ring: crate::rmap::map::Ring,
    pub neutral_ring: crate::rmap::map::Ring,
    pub moon_ring: crate::rmap::map::Ring,
}

/// The radii factors of `CreateGrids`' rings (`mPlayerInnerRadius` ...).
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRmapGameRadii {
    pub player_inner: f32,
    pub player_outer: f32,
    pub neutral_inner: f32,
    pub neutral_outer: f32,
}

/// `EERandomMap::CreateGrids`' rings: the player and neutral rings around the centre, scaled by the map past the flat
/// area's largest extent, and the moon ring outside the player ring.
pub fn rings(flat_area: Rect, map_size: i32, radii: EeRmapGameRadii) -> EeRmapGameRings {
    let abs = |v: f32| if v < 0.0 { -v } else { v };
    let mut extent = abs(flat_area.left);
    for v in [flat_area.right, flat_area.bottom, flat_area.top] {
        let v = abs(v);
        if v > extent {
            extent = v;
        }
    }
    let value = map_size as f32;
    let radius = (value - extent) * RING_SCALE;
    let half = value * 0.5;
    let center = Point::new(0.5 * map_size as f32, 0.5 * map_size as f32);
    let ring = crate::rmap::map::Ring {
        center,
        min_radius: radius * radii.player_inner,
        max_radius: radius * radii.player_outer,
    };
    let neutral_ring = crate::rmap::map::Ring {
        center,
        min_radius: radius * radii.neutral_inner,
        max_radius: radius * radii.neutral_outer,
    };
    let moon_ring = crate::rmap::map::Ring {
        center,
        max_radius: half,
        min_radius: (half - ring.max_radius) * 0.5 + ring.max_radius,
    };
    EeRmapGameRings { half_map_size: half, ring, neutral_ring, moon_ring }
}

#[cfg(test)]
mod tests;
