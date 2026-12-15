//! CPU minimap layers shared by simulation, replay capture, and display.
//! Incremental updates only need the local view of a cell. Full redraws
//! also sample the game's terrain and its per-tile list of units.

#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64
// the C++'s literals, kept
#![allow(clippy::excessive_precision)]

use ee_base::math::types::GeTransformation;
use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeVector};
use ee_base::math::um::lrintf;

/// The cells per side and in all.
pub(crate) const SIDE: i32 = 0x40;
pub(crate) const CELLS: usize = 0x1000;
/// The terrain texture's side in pixels (`kMiniMapSize`).
const PIXELS: f32 = 128.0;
/// "Not on the map" (`MoveUnit`'s -10000).
pub(crate) const OFF_MAP: i32 = -10000;
/// `gMiniMapAmbient`: the terrain colours' ambient term.
const AMBIENT: [f32; 3] = [0.102745101, 0.132549018, 0.188235298];
/// `kPixelFormatR5G6B5`.
const R5G6B5: u32 = 7;

/// A building's dot (`MMPlayerUnit`: compared by player and colour).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAppMiniMapDot {
    pub player: u16,
    pub color: u16,
    /// 1: a resource the units' dots go after
    pub flag: i32,
}

/// A unit's dot (`MMMapUnit`: compared by player, colour and tile).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAppMiniMapUnitDot {
    pub player: u16,
    pub color: u16,
    pub flag: i32,
    pub x: i32,
    pub y: i32,
}

/// What the C++ says of a doppelganger or unit: its dot (colour packed, flag), its class's tile size, a wall's
/// facing, and whether it gets a dot at all (a class with a mini map colour; for a unit also not another player's
/// foundation).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAppMiniMapItem {
    pub player: u16,
    pub color: u16,
    pub flag: i32,
    pub tile_size: i32,
    pub facing: i32,
    pub shown: bool,
    /// a wall: three more segments along its facing (`AddDoppelganger`'s `inIsWall`)
    pub wall: bool,
    /// a unit (`MoveUnit`) rather than a building's image
    pub unit: bool,
    /// the item's tile
    pub x: i32,
    pub y: i32,
}

/// A tile's sight as `TellTileVisibility` reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TileSight {
    /// `IsSeenBy(local)`, or the free camera
    pub seen: bool,
    /// `IsVisibleTo(local)`
    pub visible: bool,
    /// the local player sees all, or the free camera
    pub all: bool,
    /// `GetVisibility(local)`
    pub visibility: u32,
}

/// The C++ parts and the mesh.
pub trait CellVisibility {
    /// whether a unit dot on the tile is drawn: no tile, the local player sees it, or the free camera
    fn unit_shown(&mut self, x: i32, y: i32) -> bool;
}

pub trait MiniMapHost: CellVisibility {
    /// the tile's sight (None: no tile)
    fn tile_sight(&mut self, x: i32, y: i32) -> Option<TileSight>;
    /// `TellTile`: the tile's own doppelgangers of the local player and its living visible units, in its order
    fn tile_items(&mut self, x: i32, y: i32, out: &mut Vec<EeAppMiniMapItem>);
    /// `EETerrainTable::Get(id)->mColor`
    fn terrain_color(&mut self, id: u32) -> [f32; 3];
    // the terrain mesh
    fn valid_point(&mut self, x: u32, y: u32) -> bool;
    fn valid_tile(&mut self, x: u32, y: u32) -> bool;
    fn texture_set(&mut self, x: u32, y: u32) -> u32;
    fn vertex_color(&mut self, x: u32, y: u32) -> [f32; 3];
    fn normal(&mut self, x: u32, y: u32) -> GeVector;
}

/// The mini map's Rust half.
pub struct EeAppMiniMap {
    /// `mU1015C`: each cell's sight count (0 unexplored)
    pub counts: [u16; CELLS],
    /// `mPlayerUnits`: the buildings' dots per cell, head first
    pub dots: Vec<Vec<EeAppMiniMapDot>>,
    /// `mMapUnits`: the units' dots per cell
    pub units: Vec<Vec<EeAppMiniMapUnitDot>>,
    pub map_to_pixel: GeTransformation,
    pub pixel_to_map: GeTransformation,
    pub map_to_cell: GeTransformation,
    /// `mL12178`, `mL1217C`: the map points one pixel spans
    pub pixel_width: i32,
    pub pixel_height: i32,
    /// the world map's two side lengths (`mL195614`, `mL195610`) at the last redraw's walk
    pub width: i32,
    pub height: i32,
    /// R5G6B5 terrain pixels, in row order.
    terrain: std::sync::Mutex<Box<[u16; 128 * 128]>>,
    /// A4R4G4B4 unit/fog pixels in the same column order as counts and dots.
    pub cell_pixels: Box<[u16; CELLS]>,
}

impl Default for EeAppMiniMap {
    fn default() -> Self {
        EeAppMiniMap {
            counts: [0; CELLS],
            dots: vec![Vec::new(); CELLS],
            units: vec![Vec::new(); CELLS],
            map_to_pixel: GeTransformation::default(),
            pixel_to_map: GeTransformation::default(),
            map_to_cell: GeTransformation::default(),
            pixel_width: 0,
            pixel_height: 0,
            width: 0,
            height: 0,
            terrain: std::sync::Mutex::new(Box::new([0; 128 * 128])),
            cell_pixels: Box::new([0xf000; CELLS]),
        }
    }
}

/// `GETransformation::Apply(GE2DPoint)`.
fn apply2(t: &GeTransformation, x: f32, y: f32) -> Ge2DPoint {
    let m = &t.m;
    Ge2DPoint { x: y * m[0][1] + x * m[0][0] + m[0][3], y: x * m[1][0] + y * m[1][1] + m[1][3] }
}

/// `UMCeil`: the rounded value, one up when below.
fn ceil(v: f32) -> i32 {
    let r = lrintf(v) as i32;
    if (r as f32) < v {
        r + 1
    } else {
        r
    }
}

/// `UMFloor`: the rounded value, one down when above.
fn floor(v: f32) -> i32 {
    let r = lrintf(v) as i32;
    if (r as f32) > v {
        r - 1
    } else {
        r
    }
}

#[allow(clippy::unnecessary_cast)]
fn u(v: i32) -> u32 {
    v as u32
}

fn index(x: i32, y: i32) -> usize {
    (x * SIDE + y) as usize
}

impl EeAppMiniMap {
    /// The cell of a map point (`mMapToCell` applied, each coordinate rounded).
    fn cell(&self, x: f32, y: f32) -> (i32, i32) {
        let p = self.map_to_cell.apply_point(Ge3DPoint { x, y, z: 0.0 });
        (lrintf(p.x) as i32, lrintf(p.y) as i32)
    }

    /// The cell of an item's tile (its footprint's centre).
    fn item_cell(&self, tile_size: i32, [x, y]: [i32; 2]) -> (i32, i32) {
        let half = tile_size as f32 * 0.5;
        self.cell(half + x as f32, half + y as f32)
    }

    /// `RedrawCell`: the first shown unit's colour, else the first building's, else black, dark or grey by the count.
    pub fn redraw_cell(&mut self, h: &mut impl CellVisibility, x: i32, y: i32) {
        // A flattened index alone cannot reject a coordinate that wraps
        // into an adjacent column or beyond the last row.
        if !(0..SIDE).contains(&x) || !(0..SIDE).contains(&y) {
            return;
        }
        let i = index(x, y);
        let mut pixel = None;
        for d in &self.units[i] {
            if h.unit_shown(d.x, d.y) {
                pixel = Some(d.color);
                break;
            }
        }
        let pixel = pixel.unwrap_or_else(|| match self.dots[i].first() {
            Some(d) => d.color,
            None => match self.counts[i] {
                0 => 0xf000,
                1 => 0x7000,
                _ => 0x777,
            },
        });
        self.cell_pixels[i] = pixel;
    }

    /// `CountCellOn` (`on`) / `CountCellOff`: one sight source more or less in the cell of a tile (an unexplored
    /// cell starts at 2), the cell redrawn.
    pub fn count_cell(&mut self, h: &mut impl CellVisibility, x: i32, y: i32, on: bool) {
        let (cx, cy) = self.cell(x as f32 + 0.5, y as f32 + 0.5);
        let count = &mut self.counts[index(cx, cy)];
        *count = if !on {
            count.wrapping_sub(1)
        } else if *count != 0 {
            count.wrapping_add(1)
        } else {
            2
        };
        self.redraw_cell(h, cx, cy);
    }

    /// The wall's three further segments of an item at (x, y).
    fn wall_segments(item: &EeAppMiniMapItem, x: i32, y: i32) -> [(i32, i32); 3] {
        let s = item.tile_size;
        match item.facing {
            0 => [(x, y + s), (x, y + s * 2), (x, y + s * 3)],
            1 => [(x, y - s), (x, y - s * 2), (x, y - s * 3)],
            2 => [(x + s, y), (x + s * 2, y), (x + s * 3, y)],
            _ => [(x - s, y), (x - s * 2, y), (x - s * 3, y)],
        }
    }

    /// `AddDoppelganger` (`add`) / `RemoveDoppelganger`: a building image's dot into (or out of) its cell, a wall's
    /// next three segments too.
    pub fn building(&mut self, h: &mut impl CellVisibility, item: &EeAppMiniMapItem, x: i32, y: i32, add: bool) {
        if item.shown {
            let (cx, cy) = self.item_cell(item.tile_size, [x, y]);
            let dot = EeAppMiniMapDot { player: item.player, color: item.color, flag: item.flag };
            let list = &mut self.dots[index(cx, cy)];
            if add {
                if list.first().is_some_and(|d| d.flag != 0) {
                    list.insert(1, dot);
                } else {
                    list.insert(0, dot);
                }
            } else if let Some(at) = list.iter().position(|d| d.player == dot.player && d.color == dot.color) {
                list.remove(at);
            }
            self.redraw_cell(h, cx, cy);
        }
        if !item.wall {
            return;
        }
        let one = EeAppMiniMapItem { wall: false, ..*item };
        for (sx, sy) in Self::wall_segments(item, x, y) {
            self.building(h, &one, sx, sy, add);
        }
    }

    /// `MoveUnit(unit, old x, old y, x, y)`: the unit's dot between cells (or its tile within one); -10000 is off
    /// the map.
    pub fn move_unit(
        &mut self,
        h: &mut impl CellVisibility,
        item: &EeAppMiniMapItem,
        [old_x, old_y]: [i32; 2],
        [x, y]: [i32; 2],
    ) {
        if !item.shown || (old_x == x && old_y == y) {
            return;
        }
        let mut dot = EeAppMiniMapUnitDot { player: item.player, color: item.color, flag: item.flag, x: 0, y: 0 };
        let (mut ocx, mut ocy) = (OFF_MAP, OFF_MAP);
        let (mut cx, mut cy) = (OFF_MAP, OFF_MAP);
        if old_x != OFF_MAP {
            (ocx, ocy) = self.item_cell(item.tile_size, [old_x, old_y]);
        }
        if x != OFF_MAP {
            (cx, cy) = self.item_cell(item.tile_size, [x, y]);
        }
        let same = |a: &EeAppMiniMapUnitDot, b: &EeAppMiniMapUnitDot| {
            a.player == b.player && a.color == b.color && a.x == b.x && a.y == b.y
        };
        if cx == ocx && cy == ocy {
            dot.x = old_x;
            dot.y = old_y;
            if let Some(d) = self.units[index(ocx, ocy)].iter_mut().find(|d| same(d, &dot)) {
                d.x = x;
                d.y = y;
            }
            return;
        }
        if old_x != OFF_MAP {
            dot.x = old_x;
            dot.y = old_y;
            let list = &mut self.units[index(ocx, ocy)];
            if let Some(at) = list.iter().position(|d| same(d, &dot)) {
                list.remove(at);
            }
            self.redraw_cell(h, ocx, ocy);
        }
        if x != OFF_MAP {
            dot.x = x;
            dot.y = y;
            let list = &mut self.units[index(cx, cy)];
            if list.first().is_some_and(|d| d.flag != 0) {
                list.insert(1, dot);
            } else {
                list.insert(0, dot);
            }
            self.redraw_cell(h, cx, cy);
        }
    }

    /// `Recolor`: every other player's dots take its current colours (buildings `colors`, units `unit_colors`).
    pub fn recolor(&mut self, unit_colors: &[u16; 17], colors: &[u16; 17]) {
        for list in &mut self.dots {
            for d in list.iter_mut().filter(|d| d.player != 0) {
                d.color = colors[d.player as usize];
            }
        }
        for list in &mut self.units {
            for d in list.iter_mut().filter(|d| d.player != 0) {
                d.color = unit_colors[d.player as usize];
            }
        }
    }

    /// `TellTileVisibility`: a tile's sight into its cell, explored-only tiles once, seen ones once per viewer.
    fn tell_visibility(&mut self, h: &mut impl MiniMapHost, x: i32, y: i32) {
        let Some(s) = h.tile_sight(x, y) else { return };
        if !s.seen {
            if s.visible {
                self.count_cell(h, x, y, true);
                self.count_cell(h, x, y, false);
            }
        } else {
            if s.all {
                self.count_cell(h, x, y, true);
            }
            let mut i = s.visibility as i32 - 1;
            while i > 0 {
                self.count_cell(h, x, y, true);
                i -= 1;
            }
        }
    }

    /// `Redraw` clears the unit layer, lists and counts, then visits each tile's sight,
    /// then each tile's buildings and units, diagonal by diagonal.
    pub fn redraw(&mut self, h: &mut impl MiniMapHost) {
        self.cell_pixels.fill(0xf000);
        for i in 0..CELLS {
            self.dots[i].clear();
            self.units[i].clear();
            self.counts[i] = 0;
        }
        let order = diagonal_order(self.width, self.height);
        for &(x, y) in &order {
            self.tell_visibility(h, x, y);
        }
        let mut items = Vec::new();
        for &(x, y) in &order {
            items.clear();
            h.tile_items(x, y, &mut items);
            for item in &items {
                if item.unit {
                    self.move_unit(h, item, [OFF_MAP; 2], [item.x, item.y]);
                } else {
                    self.building(h, item, x, y, true);
                }
            }
        }
    }

    /// `GetPixelColor(x, y)`: the lit average of the map vertices under a terrain pixel plus the ambient, or the
    /// nearest vertex's when none falls inside; clamped (black when the nearest is off the map or unlit).
    pub fn pixel_color(&self, h: &mut impl MiniMapHost, light: GeVector, x: i32, y: i32) -> [f32; 3] {
        let (fx, fy) = (x as f32, y as f32);
        let mut out = [0.0f32; 3];
        let mut count = 0.0f32;
        let (left, top, right, bottom) = (fx - 0.5, fy - 0.5, fx + 0.5, fy + 0.5);
        let start_x = ceil(apply2(&self.pixel_to_map, fx - 0.5, fy - 0.5).x);
        let mut ty = ceil(apply2(&self.pixel_to_map, fx - 0.5, fy + 0.5).y);
        let end_x = self.pixel_width + start_x;
        let end_y = self.pixel_height + ty;
        while ty < end_y {
            for tx in start_x..end_x {
                if !h.valid_point(u(tx), u(ty)) {
                    continue;
                }
                let p = apply2(&self.map_to_pixel, tx as f32, ty as f32);
                if !(p.x >= left && p.x <= right && p.y >= top && p.y <= bottom) {
                    continue;
                }
                let (vc, t, n) = vertex(h, tx, ty);
                let lit = light.x * n.x + light.y * n.y + light.z * n.z;
                if lit > 0.0 {
                    out[0] += t[0] * vc[0] * lit;
                    out[1] += vc[1] * t[1] * lit;
                    out[2] += vc[2] * t[2] * lit;
                }
                count += 1.0;
            }
            ty += 1;
        }
        if count != 0.0 {
            let scale = 1.0 / count;
            out[0] = out[0] * scale + AMBIENT[0];
            out[1] = AMBIENT[1] + out[1] * scale;
            out[2] = AMBIENT[2] + out[2] * scale;
        } else {
            let p = apply2(&self.pixel_to_map, fx, fy);
            let tx = lrintf(p.x) as i32;
            let ty = lrintf(p.y) as i32;
            if !h.valid_point(u(tx), u(ty)) {
                return out;
            }
            let (vc, t, n) = vertex(h, tx, ty);
            let lit = light.x * n.x + light.y * n.y + light.z * n.z;
            if lit <= 0.0 {
                return out;
            }
            out[0] = t[0] * vc[0] * lit + AMBIENT[0];
            out[1] = AMBIENT[1] + vc[1] * t[1] * lit;
            out[2] = AMBIENT[2] + vc[2] * t[2] * lit;
        }
        // GEColor::Normalize (f32::clamp tests below then above, as it: a NaN or -0 kept)
        out.map(|c| c.clamp(0.0, 1.0))
    }

    /// Update one rectangle and expose exactly this revision to the capture writer.
    /// Empty rectangles still produce a record. Reject invalid bounds before any write.
    pub fn redraw_pixels(
        &self,
        h: &mut impl MiniMapHost,
        light: GeVector,
        [left, right, bottom, top]: [i32; 4],
        capture: impl FnOnce(&[u16], usize),
    ) {
        if ![left, right, bottom, top].into_iter().all(|edge| (0..=128).contains(&edge)) {
            return;
        }
        let mut terrain = self.terrain.lock().unwrap_or_else(|e| e.into_inner());
        for y in bottom..top {
            for x in left..right {
                let c = self.pixel_color(h, light, x, y);
                terrain[128 * y as usize + x as usize] =
                    ee_data::pixel::pack_float(R5G6B5, c[0], c[1], c[2], 1.0) as u16;
            }
        }
        capture(terrain.as_slice(), 128);
    }

    /// Composite terrain and unit/fog cells into the RGBA image used by both HUD render paths.
    pub fn composite_rgba(&self) -> Vec<u8> {
        let terrain = self.terrain.lock().unwrap_or_else(|e| e.into_inner());
        let min_side = self.width.min(self.height);
        let cell_extent = if min_side > 0 && min_side < SIDE { min_side as f32 } else { SIDE as f32 };
        let mut out = vec![0u8; 128 * 128 * 4];
        for y in 0..128usize {
            let cy = (((y as f32 + 0.5) * (1.0 / 128.0)) * cell_extent).floor().clamp(0.0, (SIDE - 1) as f32) as usize;
            for x in 0..128usize {
                let cx =
                    (((x as f32 + 0.5) * (1.0 / 128.0)) * cell_extent).floor().clamp(0.0, (SIDE - 1) as f32) as usize;
                let t565 = terrain[y * 128 + x];
                let tr = (((t565 >> 11) & 0x1f) as u32 * 255 / 31) as u32;
                let tg = (((t565 >> 5) & 0x3f) as u32 * 255 / 63) as u32;
                let tb = ((t565 & 0x1f) as u32 * 255 / 31) as u32;

                let cell = self.cell_pixels[cx * SIDE as usize + cy];
                let ca = ((cell >> 12) & 0xf) as u32 * 17;
                let cr = ((cell >> 8) & 0xf) as u32 * 17;
                let cg = ((cell >> 4) & 0xf) as u32 * 17;
                let cb = (cell & 0xf) as u32 * 17;

                let inv = 255 - ca;
                let r = ((cr * ca + tr * inv + 127) / 255) as u8;
                let g = ((cg * ca + tg * inv + 127) / 255) as u8;
                let b = ((cb * ca + tb * inv + 127) / 255) as u8;

                let dst = (y * 128 + x) * 4;
                out[dst] = r;
                out[dst + 1] = g;
                out[dst + 2] = b;
                out[dst + 3] = 255;
            }
        }
        out
    }

    /// `RedrawRect`'s pixel rectangle of a map rectangle: (left, right, bottom, top) clamped to the texture.
    pub fn pixel_rect(&self, [left, right, bottom, top]: [i32; 4]) -> [i32; 4] {
        let clamp = |v: f32, low_first: bool| {
            if low_first {
                if v < 0.0 {
                    0
                } else if v > PIXELS {
                    0x80
                } else {
                    floor(v)
                }
            } else if v > PIXELS {
                0x80
            } else if v < 0.0 {
                0
            } else {
                floor(v)
            }
        };
        let min_x = clamp(apply2(&self.map_to_pixel, left as f32, top as f32).x, true);
        let min_y = clamp(apply2(&self.map_to_pixel, left as f32, bottom as f32).y, true);
        let max_x = clamp(apply2(&self.map_to_pixel, right as f32, bottom as f32).x, false);
        let max_y = clamp(apply2(&self.map_to_pixel, right as f32, top as f32).y, false);
        [min_x, max_x, min_y, max_y]
    }
}

/// A vertex's colour, its terrain's colour and its normal.
fn vertex(h: &mut impl MiniMapHost, x: i32, y: i32) -> ([f32; 3], [f32; 3], GeVector) {
    let vc = h.vertex_color(u(x), u(y));
    let id = terrain_at(h, u(x), u(y));
    let t = h.terrain_color(id);
    let n = h.normal(u(x), u(y));
    (vc, t, n)
}

/// The tile's terrain at a vertex: the tile above and right of it, else the one to its left, below, below left.
fn terrain_at(h: &mut impl MiniMapHost, x: u32, y: u32) -> u32 {
    if h.valid_tile(x, y) {
        return h.texture_set(x, y);
    }
    if h.valid_tile(x.wrapping_sub(1), y) {
        return h.texture_set(x.wrapping_sub(1), y);
    }
    if h.valid_tile(x, y.wrapping_sub(1)) {
        return h.texture_set(x, y.wrapping_sub(1));
    }
    h.texture_set(x.wrapping_sub(1), y.wrapping_sub(1))
}

/// `Redraw`'s tile order on a map of the two side lengths: the diagonals' pairs, then the two edges.
pub fn diagonal_order(width: i32, height: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for i in 0..width {
        let (mut x, mut y) = (i, height + i);
        for _ in 0..height.max(0) {
            out.push((x, y));
            x += 1;
            out.push((x, y));
            y -= 1;
        }
    }
    let (mut x, mut y) = (0, height - 1);
    while x < height {
        out.push((x, y));
        x += 1;
        y -= 1;
    }
    for i in 0..width {
        out.push((height + i, i));
    }
    out
}

// the constants (static_assert'd in EEMiniMap.cpp)
/// A class without a mini map colour.
const MM_NO_COLOR: i32 = 0x44;
/// `kUnitCategoryResource`, `kUnitTypeResForageBush`, `kUnitTypeAirport`.
const MM_CATEGORY_RESOURCE: u32 = 1;
const MM_TYPE_FORAGE_BUSH: u32 = 0x37;
const MM_TYPE_AIRPORT: u32 = 0x42;
/// `kResourceStone`, `kResourceGold`, `kResourceIron`.
const MM_RESOURCE_STONE: i32 = 4;
const MM_RESOURCE_GOLD: i32 = 5;
const MM_RESOURCE_IRON: i32 = 6;

pub fn pack_a4r4g4b4(c: ee_base::records::GeColor) -> u16 {
    ee_data::pixel::pack_float(2, c.red, c.green, c.blue, 1.0) as u16
}

fn pack_table_color(idx: i32, table_col: u32) -> u16 {
    let mut c = [0.0f32; 3];
    ee_data::tables::ee_data_player_color(idx as u32 as usize, table_col, &mut c);
    ee_data::pixel::pack_float(2, c[0], c[1], c[2], 1.0) as u16
}

/// A resource whose dot hides the units' dots after it: a forage bush, iron, gold or stone.
fn hides_units([category, unit_type]: [u32; 2], resource: i32) -> bool {
    category == MM_CATEGORY_RESOURCE
        && (unit_type == MM_TYPE_FORAGE_BUSH
            || resource == MM_RESOURCE_IRON
            || resource == MM_RESOURCE_GOLD
            || resource == MM_RESOURCE_STONE)
}

/// A building added directly supplies its wall flag. Redrawing from a tile
/// instead uses the airport class rule. Unit dots use live resource data.
#[derive(Clone, Copy)]
pub enum Dot {
    Building(Option<bool>),
    Unit,
}

/// Snapshot the class, owner, and complex part together. Resolve palette colours
/// after returning the borrow, before handing the completed item to the layers.
pub struct Snapshot {
    item: EeAppMiniMapItem,
    index: i32,
    color: Option<ee_base::records::GeColor>,
}

impl Snapshot {
    pub fn read(world: &crate::World, unit: &crate::world::Unit, dot: Dot) -> Option<Self> {
        Self::from_class(world, unit, world.class(unit.unit.mUnitClass?)?, dot)
    }

    fn from_class(
        world: &crate::World,
        unit: &crate::world::Unit,
        class: &crate::world::UnitClass,
        dot: Dot,
    ) -> Option<Self> {
        let class = &class.fields;
        let complex = unit.unit.mComplexUnit.and_then(|id| world.units().get(id));
        let mut item = EeAppMiniMapItem {
            shown: class.mMiniMapColor != MM_NO_COLOR,
            tile_size: class.mTileSize,
            ..Default::default()
        };
        let resource = match dot {
            Dot::Building(wall) => {
                item.wall = wall.unwrap_or(class.mUnitType == MM_TYPE_AIRPORT);
                if item.wall {
                    item.facing = complex?.complex.mFacing as i32;
                }
                class.mResourceType
            }
            Dot::Unit => {
                item.unit = true;
                item.x = unit.rts.mTileX;
                item.y = unit.rts.mTileY;
                if item.shown && complex.is_some_and(|c| c.complex.mIsFoundation) {
                    let current = crate::world::WorldView::from_world(world)
                        .and_then(|w| w.current_player())
                        .map_or(0, |p| p.handle());
                    item.shown = unit.rts.mPlayer.is_some_and(|id| world.player_handle(id) == current);
                }
                unit.unit.mResourceType as i32
            }
        };
        let color = if item.shown {
            let id = unit.rts.mPlayer?;
            // A loading map can refer to a staged owner before its slot is installed.
            let player = world.player(id).or_else(|| world.player_by_handle(world.player_handle(id)))?;
            item.player = player.rts.mPlayerID as u16;
            item.flag = i32::from(hides_units([class.mCategory, class.mUnitType], resource));
            Some(if item.unit { player.objects.mColor } else { player.objects.mShadeColor })
        } else {
            None
        };
        Some(Self { item, index: class.mMiniMapColor, color })
    }
    pub fn finish(self) -> EeAppMiniMapItem {
        let Self { mut item, index, color } = self;
        if let Some(color) = color {
            item.color = if item.player == 0 {
                pack_table_color(index, if item.unit { 1 } else { 2 })
            } else {
                pack_a4r4g4b4(color)
            };
        }
        item
    }
}

#[cfg(test)]
mod resource_tests {
    use super::*;
    #[test]
    fn the_resources_that_hide_the_units() {
        assert!(hides_units([1, 0x37], 0));
        assert!(hides_units([1, 0], 6));
        assert!(hides_units([1, 0], 4));
        assert!(!hides_units([1, 0], 2));
        assert!(!hides_units([2, 0x37], 6));
    }
}

/// Only the camera and minimap participate in sight notifications. Neither
/// holds a reference back to the map or to its simulation arena.
#[derive(Clone, Debug)]
pub(crate) struct SightDisplay {
    pub(crate) recording: std::sync::Arc<super::capture::Recording>,
    camera: std::sync::Arc<crate::world::camera_targets::CameraTargets>,
    minimap: std::sync::Arc<crate::app::minimap_state::MiniMap>,
}

impl SightDisplay {
    pub(crate) fn new(world: &crate::World) -> Self {
        Self {
            recording: world.shared.recording.clone(),
            camera: world.shared.camera.clone(),
            minimap: world.shared.minimap.clone(),
        }
    }
}

#[test]
fn installing_a_map_rebinds_its_minimap_and_camera() {
    let mut first = crate::World::new();
    let mut second = crate::World::new();
    let key = first.install_map(Box::new(crate::world::Map::new(1.)));
    let old = first.map_by_handle(key).unwrap().sight_display.as_ref().unwrap().clone();
    let moved = first.remove_map(key).unwrap();
    let key = second.install_map(moved);
    let new = second.map_by_handle(key).unwrap().sight_display.as_ref().unwrap();
    assert!(std::sync::Arc::ptr_eq(&old.recording, &first.shared.recording));
    assert!(std::sync::Arc::ptr_eq(&new.recording, &second.shared.recording));
    let owner = second.map_by_handle(key).unwrap().recording().unwrap();
    assert!(std::ptr::eq(owner, second.shared.recording.as_ref()));
    old.camera.set_free(true);
    new.camera.set_free(false);
    assert!(first.shared.camera.free());
    assert!(!second.shared.camera.free());
    assert!(std::sync::Arc::ptr_eq(&old.minimap, &first.shared.minimap));
    assert!(std::sync::Arc::ptr_eq(&new.minimap, &second.shared.minimap));
    assert!(!std::sync::Arc::ptr_eq(&old.minimap, &new.minimap));
}

#[cfg(not(test))]
pub mod live {
    use super::*;
    use crate::world::{view::WorldPublication, WorldView};

    /// A dot is visible if its tile is absent, visible to the local player,
    /// or the camera is unconstrained. Read these without entering game code.
    struct Viewer<'a> {
        world: Option<crate::world::WorldView<'a>>,
        free: bool,
    }

    impl CellVisibility for Viewer<'_> {
        fn unit_shown(&mut self, x: i32, y: i32) -> bool {
            if self.free {
                return true;
            }
            let Some(w) = self.world else {
                return true;
            };
            let Some(tile) = w.map().and_then(|m| m.tile(x.into(), y.into())) else {
                return true;
            };
            w.current_player().is_some_and(|p| p.sees_all() || tile.visibility(p.id() as usize) > 1)
        }
    }

    fn edit(state: &SightDisplay, world: Option<WorldView<'_>>, f: impl FnOnce(&mut EeAppMiniMap, &mut Viewer<'_>)) {
        state.minimap.visit(|map| f(&mut map.layers, &mut Viewer { world, free: state.camera.free() }));
    }

    struct Item {
        dot: EeAppMiniMapItem,
        at: [i32; 2],
        display: SightDisplay,
        publication: WorldPublication,
    }

    pub(crate) enum Building {
        AddAt(u64),
        RemoveAt([i32; 2]),
    }

    /// A building may be drawn at a different unit's tile. Resolve its
    /// image, source class and placement together before entering the renderer.
    fn item(handle: u64, building: Option<(Building, bool)>) -> Option<Item> {
        use crate::units::rec::{with_unit_and_class, UnitKey};
        let (key, dot, site) = match building {
            Some((change, wall)) => {
                let image = crate::units::obj_fields::doppelganger_id(handle)?;
                (UnitKey::Doppelganger(image), Dot::Building(Some(wall)), Some(change))
            }
            None => (UnitKey::Handle(handle), Dot::Unit, None),
        };
        let (snapshot, at, display, publication) = with_unit_and_class(key, |world, unit, class| {
            let at = match site {
                Some(Building::AddAt(source)) => {
                    world.units().get_by_handle(source).map_or([0, 0], |u| [u.rts.mTileX, u.rts.mTileY])
                }
                Some(Building::RemoveAt(at)) => at,
                None => [0, 0],
            };
            Some((
                Snapshot::from_class(world, unit, class?, dot)?,
                at,
                SightDisplay::new(world),
                WorldPublication::from_world(world),
            ))
        })??;
        Some(Item { dot: snapshot.finish(), at, display, publication })
    }

    pub(crate) fn count_cell(display: &SightDisplay, world: Option<WorldView<'_>>, x: i32, y: i32, on: bool) {
        edit(display, world, |map, viewer| map.count_cell(viewer, x, y, on));
    }

    pub enum Movement {
        Show,
        Hide,
        MoveTo([i32; 2]),
        Place([i32; 2]),
    }
    pub fn move_unit(unit: u64, movement: Movement) {
        let Some(Item { dot: item, display, publication, .. }) = item(unit, None) else { return };
        let current = [item.x, item.y];
        let (from, to) = match movement {
            Movement::Show => ([OFF_MAP; 2], current),
            Movement::Hide => (current, [OFF_MAP; 2]),
            Movement::MoveTo(to) => (current, to),
            Movement::Place(to) => ([OFF_MAP; 2], to),
        };
        edit(&display, publication.read().view(), |map, viewer| map.move_unit(viewer, &item, from, to));
    }

    pub(crate) fn building(handle: u64, change: Building, wall: bool) {
        let add = matches!(change, Building::AddAt(_));
        let Some(Item { dot: item, at: [x, y], display, publication }) = item(handle, Some((change, wall))) else {
            return;
        };
        edit(&display, publication.read().view(), |map, viewer| map.building(viewer, &item, x, y, add));
    }
}
