//! The map's terrain edits whole in Rust (the Graphics + LLE cluster, round 1; `RTSMap.cpp` 0x121e7d..0x123389): the
//! scenario editor's raise and smooth of a rectangle (`Raise`) with its ring spreads (`SpreadUp`, `SpreadDown`,
//! `SpreadLeft`, `SpreadRight`), the vertex smoothing (`SmoothVertex`) and the four tiles' upkeep around a changed
//! vertex (`UpdateTiles`), the two tile tests the random map, the ghost units and the wall planner ask
//! (`GetNumRaisedCorners`, `IsTileFlat`), and the selected group's continent outlines (`BuildAreaOutlines`,
//! `AddOutlineEdge`: the tile runs the terrain draws).
//!
//! The terrain is the map's field (`field.rs`); what stays the game's is the map's tiles (their height member, their units put back on the ground: `PlaceUnitOnGround`) and its
//! water upkeep (`UpdateWater`), both virtuals of `EEMap`, asked through [`EeGeMapHost`]. The arithmetic is the
//! original's in its order (RUST_PLAN 2.1): the editor's actions run in the simulation.

use crate::terrain::field::TerrainField;
use crate::world::map_fields::EeUnitsRtsMapFields;
use ee_base::math::types::{Ge3DLine, Ge3DPoint};
use ee_base::math::um;

/// `kNegativeHeightEpsilon` (0x441dbc) and `kHeightEpsilon` (EEGlobalConstants): a smoothed height this close to 0
/// is 0.
const NEGATIVE_HEIGHT_EPSILON: f32 = -0.01;
const HEIGHT_EPSILON: f32 = 0.01;
/// `kFlatSlope` (0x441d8c)
const FLAT_SLOPE: f32 = 0.7;

/// The terrain and the map's tiles as the edits use them.
pub trait Terrain {
    fn valid_point(&self, x: u32, y: u32) -> bool;
    fn valid_tile(&self, x: u32, y: u32) -> bool;
    fn z(&self, x: u32, y: u32) -> f32;
    fn set_z(&mut self, x: u32, y: u32, z: f32);
    fn set_water(&mut self, x: u32, y: u32, water: bool);
    fn vertex_normal(&mut self, x: u32, y: u32);
    fn shorelines(&mut self, x: u32, y: u32);
    /// `GetTile(x, y) != NULL`
    fn has_tile(&self, x: u32, y: u32) -> bool;
    /// The tile's `mHeight` set, then each of its units put back on the ground (`PlaceUnitOnGround`)
    fn settle_tile(&mut self, x: u32, y: u32, height: f32);
    /// `UpdateWater(x, y)` (a vertex crossed the sea level)
    fn update_water(&mut self, x: i32, y: i32);
}

fn min(a: f32, b: f32) -> f32 {
    if a < b {
        a
    } else {
        b
    }
}

fn max_l(a: i32, b: i32) -> i32 {
    if a > b {
        a
    } else {
        b
    }
}

/// `UpdateTiles(x, y)` (0x1225fa): each valid tile of the four around the vertex gets its lowest corner as its height
/// (water below 0), and its units are put back on the ground.
pub fn update_tiles<T: Terrain>(t: &mut T, x: i32, y: i32) {
    for ty in y - 1..=y {
        for tx in x - 1..=x {
            let (ux, uy) = (tx as u32, ty as u32);
            if !t.valid_tile(ux, uy) {
                continue;
            }
            let mut height = min(t.z(ux, uy), t.z(ux.wrapping_add(1), uy));
            height = min(height, t.z(ux, uy.wrapping_add(1)));
            height = min(height, t.z(ux.wrapping_add(1), uy.wrapping_add(1)));
            t.set_water(ux, uy, height < 0.0);
            t.settle_tile(ux, uy, height);
        }
    }
}

/// `SmoothVertex(x, y, from_x, from_y, slope)`: the vertex at `at` brought within the slope (times the distance) of its
/// neighbour, copied at slope 0; -1 raised, 1 lowered or copied, 0 unchanged. A change updates the tiles and, when
/// the vertex crosses or stays below the sea level, the water.
pub fn smooth_vertex<T: Terrain>(t: &mut T, at: (u32, u32), from: (u32, u32), slope: f32) -> i32 {
    let ((x, y), (from_x, from_y)) = (at, from);
    let mut result = 0;
    if !(t.valid_point(x, y) && t.valid_point(from_x, from_y)) {
        return result;
    }
    let mut old_z = 0.0;
    if slope == 0.0 {
        old_z = t.z(x, y);
        let from = t.z(from_x, from_y);
        t.set_z(x, y, from);
        result = 1;
    } else {
        let dy = y.wrapping_sub(from_y) as i32;
        let dx = x.wrapping_sub(from_x) as i32;
        let slope = um::sqrt((dy.wrapping_mul(dy)) as f32 + (dx.wrapping_mul(dx)) as f32) * slope;
        let z = t.z(x, y);
        let from = t.z(from_x, from_y);
        if z < from {
            let target = from - slope;
            if z < target {
                old_z = t.z(x, y);
                t.set_z(x, y, if target > NEGATIVE_HEIGHT_EPSILON && target < HEIGHT_EPSILON { 0.0 } else { target });
                result = -1;
            }
        } else {
            let target = from + slope;
            if z > target {
                old_z = t.z(x, y);
                t.set_z(x, y, if target > NEGATIVE_HEIGHT_EPSILON && target < HEIGHT_EPSILON { 0.0 } else { target });
                result = 1;
            }
        }
    }
    if result != 0 {
        update_tiles(t, x as i32, y as i32);
        if (old_z < 0.0 && t.z(x, y) >= 0.0) || t.z(x, y) < 0.0 {
            t.update_water(x as i32, y as i32);
        }
    }
    result
}

/// The rings' heights: `height` scaled down by the step over `height * slope` steps, the full height at the last.
struct Steps {
    height: f32,
    slope: f32,
    count: u32,
    step: u32,
}

impl Steps {
    fn new(height: f32, slope: f32) -> Steps {
        let steps = height / (height * slope);
        Steps { height, slope, count: um::floor_unsigned(steps), step: 1 }
    }
    fn next(&mut self) -> f32 {
        if self.step == self.count {
            self.height
        } else {
            let h = self.step as f32 * self.height * self.slope;
            self.step += 1;
            h
        }
    }
}

/// `SpreadDown` (0x121e7d): the rows below the raised area smoothed ring by ring until nothing changes; the deepest
/// ring that moved a corner kept in `ring_left` / `ring_right` (`mL195600`, `mL195604`); the lowest row reached.
/// `span` is the area's (left, right) columns, `end` its bottom row.
pub fn spread_down<T: Terrain>(
    t: &mut T,
    f: &mut EeUnitsRtsMapFields,
    span: (i32, i32),
    end: i32,
    height: f32,
    slope: f32,
) -> i32 {
    let (x, y) = span;
    let mut steps = Steps::new(height, slope);
    let mut ring = 0;
    loop {
        let mut changed = false;
        ring += 1;
        let h = steps.next();
        let left = x - ring;
        let right = y + ring + 1;
        let row = end - ring;
        for column in left..=right {
            let (cx, cy) = (column as u32, row as u32);
            if column == left {
                if smooth_vertex(t, (cx, cy), ((column + 1) as u32, (row + 1) as u32), h) != 0 {
                    if ring > f.mL195600 {
                        f.mL195600 = ring;
                    }
                    changed = true;
                }
            } else if column == right {
                if smooth_vertex(t, (cx, cy), ((column - 1) as u32, (row + 1) as u32), h) != 0 {
                    if ring > f.mL195604 {
                        f.mL195604 = ring;
                    }
                    changed = true;
                }
            } else if smooth_vertex(t, (cx, cy), (cx, (row + 1) as u32), h) != 0 {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    end - ring
}

/// `SpreadUp`: the rows above, ring by ring; the last ring that moved a corner kept (overwritten, not the deepest);
/// the highest row reached.
/// `span` is the area's (left, right) columns, `end` its top row.
pub fn spread_up<T: Terrain>(
    t: &mut T,
    f: &mut EeUnitsRtsMapFields,
    span: (i32, i32),
    end: i32,
    height: f32,
    slope: f32,
) -> i32 {
    let (x, y) = span;
    let mut steps = Steps::new(height, slope);
    let mut ring = 0;
    loop {
        let mut changed = false;
        ring += 1;
        let h = steps.next();
        let left = x - ring;
        let right = y + ring + 1;
        let row = end + ring + 1;
        for column in left..=right {
            let (cx, cy) = (column as u32, row as u32);
            if column == left {
                if smooth_vertex(t, (cx, cy), ((column + 1) as u32, (row - 1) as u32), h) != 0 {
                    f.mL195600 = ring;
                    changed = true;
                }
            } else if column == right {
                if smooth_vertex(t, (cx, cy), ((column - 1) as u32, (row - 1) as u32), h) != 0 {
                    f.mL195604 = ring;
                    changed = true;
                }
            } else if smooth_vertex(t, (cx, cy), (cx, (row - 1) as u32), h) != 0 {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    ring + end
}

/// `SpreadLeft`: the columns left of the area until nothing changes and the corner rings are covered; the leftmost
/// column reached.
/// `span` is the area's (left column, top row), `end` its bottom row.
pub fn spread_left<T: Terrain>(
    t: &mut T,
    f: &EeUnitsRtsMapFields,
    span: (i32, i32),
    end: i32,
    height: f32,
    slope: f32,
) -> i32 {
    let (x, y) = span;
    let mut steps = Steps::new(height, slope);
    let mut ring = 0;
    let mut changed = true;
    while changed || f.mL195600 > ring {
        changed = false;
        ring += 1;
        let h = steps.next();
        let start = ring + y + 1;
        let bottom = end - ring;
        let column = x - ring;
        let cx = column as u32;
        let mut row = start;
        while row >= bottom {
            let cy = row as u32;
            let from = if row == start {
                (row - 1) as u32
            } else if row == bottom {
                (row + 1) as u32
            } else {
                cy
            };
            if smooth_vertex(t, (cx, cy), ((column + 1) as u32, from), h) != 0 {
                changed = true;
            }
            row -= 1;
        }
    }
    x - max_l(f.mL195600, ring)
}

/// `SpreadRight`: the columns right of the area, likewise; the rightmost column reached.
/// `span` is the area's (right column, top row), `end` its bottom row.
pub fn spread_right<T: Terrain>(
    t: &mut T,
    f: &EeUnitsRtsMapFields,
    span: (i32, i32),
    end: i32,
    height: f32,
    slope: f32,
) -> i32 {
    let (x, y) = span;
    let mut steps = Steps::new(height, slope);
    let mut ring = 0;
    let mut changed = true;
    let mut bottom = end;
    while changed || f.mL195604 > ring {
        changed = false;
        ring += 1;
        bottom -= 1;
        let h = steps.next();
        let start = ring + y + 1;
        let column = ring + x + 1;
        let cx = column as u32;
        let mut row = start;
        while row >= bottom {
            let cy = row as u32;
            let from = if row == start {
                (row - 1) as u32
            } else if row == bottom {
                (row + 1) as u32
            } else {
                cy
            };
            if smooth_vertex(t, (cx, cy), ((column - 1) as u32, from), h) != 0 {
                changed = true;
            }
            row -= 1;
        }
    }
    if f.mL195604 > ring {
        return f.mL195604 + x;
    }
    x + ring
}

/// `Raise(left, right, top, bottom, height, slope, edge height, edge slope, raise)` (0x123389): with `raise`, the
/// rectangle's first vertex set to the height; every vertex smoothed against its upper and left neighbours, then the
/// edges spread; the normals and shorelines around recomputed; the changed rectangle written back.
#[allow(clippy::too_many_arguments)]
pub fn raise<T: Terrain>(
    t: &mut T,
    f: &mut EeUnitsRtsMapFields,
    bounds: &mut [i32; 4],
    height: f32,
    slope: f32,
    edge_height: f32,
    edge_slope: f32,
    raise: bool,
) {
    let [left, right, top, bottom] = *bounds;
    let mut done = !raise;
    f.mL195600 = 0;
    f.mL195604 = 0;
    let mut y = top + 1;
    while y >= bottom {
        for x in left..=right + 1 {
            let (ux, uy) = (x as u32, y as u32);
            if !t.valid_point(ux, uy) {
                continue;
            }
            if !done {
                let old_z = t.z(ux, uy);
                t.set_z(ux, uy, height);
                update_tiles(t, x, y);
                if (old_z < 0.0 && t.z(ux, uy) >= 0.0) || t.z(ux, uy) < 0.0 {
                    t.update_water(x, y);
                }
                done = true;
            }
            if x == left && y == top + 1 {
            } else if x == left {
                smooth_vertex(t, (ux, uy), (ux, (y + 1) as u32), slope);
                smooth_vertex(t, (ux, uy), ((x + 1) as u32, (y + 1) as u32), slope);
            } else if y == top + 1 {
                smooth_vertex(t, (ux, uy), ((x - 1) as u32, uy), slope);
            } else {
                smooth_vertex(t, (ux, uy), ((x - 1) as u32, (y + 1) as u32), slope);
                smooth_vertex(t, (ux, uy), ((x - 1) as u32, uy), slope);
                smooth_vertex(t, (ux, uy), (ux, (y + 1) as u32), slope);
            }
        }
        y -= 1;
    }
    let new_top = spread_up(t, f, (left, right), top, edge_height, edge_slope);
    let new_bottom = spread_down(t, f, (left, right), bottom, edge_height, edge_slope);
    let new_left = spread_left(t, f, (left, top), bottom, edge_height, edge_slope);
    let new_right = spread_right(t, f, (right, top), bottom, edge_height, edge_slope);
    for ny in new_bottom - 1..=new_top + 1 {
        for nx in new_left - 1..=new_right + 1 {
            if t.valid_point(nx as u32, ny as u32) {
                t.vertex_normal(nx as u32, ny as u32);
            }
        }
    }
    for sy in new_bottom - 1..=new_top + 1 {
        for sx in new_left - 1..=new_right + 1 {
            if t.valid_tile(sx as u32, sy as u32) {
                t.shorelines(sx as u32, sy as u32);
            }
        }
    }
    *bounds = [new_left, new_right, new_top, new_bottom];
}

/// `GetNumRaisedCorners(x, y)` (0x1222ed): the tile's corners at least 0.4 above its lowest (0 off the map).
pub fn raised_corners<T: Terrain>(t: &T, x: u32, y: u32) -> i32 {
    if !t.has_tile(x, y) {
        return 0;
    }
    let z00 = t.z(x, y);
    let z10 = t.z(x.wrapping_add(1), y);
    let z01 = t.z(x, y.wrapping_add(1));
    let z11 = t.z(x.wrapping_add(1), y.wrapping_add(1));
    let lowest = min(z00, min(z10, min(z01, z11)));
    [z00, z10, z01, z11].iter().filter(|&&z| z - lowest >= 0.4).count() as i32
}

/// `IsTileFlat(x, y)`: the tile's corners differ by at most 0.7 times the map's tile size (false off the map).
pub fn tile_flat<T: Terrain>(t: &T, tile_size: f32, x: u32, y: u32) -> bool {
    if !t.has_tile(x, y) {
        return false;
    }
    let mut low = t.z(x, y);
    let mut high = low;
    for z in [t.z(x.wrapping_add(1), y), t.z(x, y.wrapping_add(1)), t.z(x.wrapping_add(1), y.wrapping_add(1))] {
        if z < low {
            low = z;
        }
        if z > high {
            high = z;
        }
    }
    high - low <= FLAT_SLOPE * tile_size
}

/// A `U2DRectangle<long>` in the C++'s member order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeGeAreaRect {
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
    pub top: i32,
}

impl EeGeAreaRect {
    /// `Contains(point)`: inside, the edges included
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

/// `AddOutlineEdge(start, end, continent)`: one run; on a space map the runs of the edge's tiles on the continent.
fn outline_edge(
    start: (i32, i32),
    end: (i32, i32),
    continent: u16,
    space: bool,
    continent_at: &mut dyn FnMut(i32, i32) -> u16,
    run: &mut dyn FnMut([i32; 4]),
) {
    if !space {
        run([start.0, start.1, end.0, end.1]);
        return;
    }
    let (mut x, mut y) = start;
    let (mut run_x, mut run_y) = (x, y);
    let (dx, dy, count) = if start.0 == end.0 { (0, 1, end.1 - start.1) } else { (1, 0, end.0 - start.0) };
    let mut in_run = false;
    for _ in 0..=count {
        let here = continent_at(x, y);
        if !in_run {
            if here == continent {
                run_x = x;
                run_y = y;
                in_run = true;
            }
        } else if here != continent {
            run([run_x, run_y, x, y]);
            in_run = false;
        }
        x += dx;
        y += dy;
    }
    if in_run {
        run([run_x, run_y, x - dx, y - dy]);
    }
}

/// `BuildAreaOutlines(areas, continents)`: every unit edge of each area not inside another area of its continent
/// that does not share the edge's line, as runs (the top edges, the bottom, the left, the right, area by area).
pub fn area_outlines(
    areas: &[EeGeAreaRect],
    continents: &[u16],
    space: bool,
    continent_at: &mut dyn FnMut(i32, i32) -> u16,
    run: &mut dyn FnMut([i32; 4]),
) {
    let n = areas.len();
    for i in 0..n {
        let a = areas[i];
        let c = continents[i];
        // the edge from `s` to `e` is covered by another area of the continent whose `side` differs
        let covered = |s: (i32, i32), e: (i32, i32), other: &dyn Fn(&EeGeAreaRect) -> bool| {
            (0..n).any(|j| {
                j != i
                    && continents[j] == c
                    && areas[j].contains(s.0, s.1)
                    && areas[j].contains(e.0, e.1)
                    && other(&areas[j])
            })
        };
        for x in a.left..a.right {
            let (s, e) = ((x, a.top), (x + 1, a.top));
            if !covered(s, e, &|o| o.top != a.top) {
                outline_edge(s, e, c, space, continent_at, run);
            }
        }
        for x in a.left..a.right {
            let (s, e) = ((x, a.bottom), (x + 1, a.bottom));
            if !covered(s, e, &|o| o.bottom != a.bottom) {
                outline_edge(s, e, c, space, continent_at, run);
            }
        }
        for y in a.top..a.bottom {
            let (s, e) = ((a.left, y), (a.left, y + 1));
            if !covered(s, e, &|o| o.left != a.left) {
                outline_edge(s, e, c, space, continent_at, run);
            }
        }
        for y in a.top..a.bottom {
            let (s, e) = ((a.right, y), (a.right, y + 1));
            if !covered(s, e, &|o| o.right != a.right) {
                outline_edge(s, e, c, space, continent_at, run);
            }
        }
    }
}

/// Selection rectangles arrive as [left, right, top, bottom]. Only paired
/// rectangles and continent IDs participate in the outline.
pub(crate) fn selection_runs(
    areas: &[[i64; 4]],
    continents: &[u16],
    space: bool,
    continent_at: &mut dyn FnMut(i32, i32) -> u16,
    runs: &mut Vec<crate::world::map_fields::EeMapTileRun>,
) {
    runs.clear();
    let rects: Vec<_> = areas
        .iter()
        .take(continents.len())
        .map(|&[left, right, top, bottom]| EeGeAreaRect {
            bottom: bottom as i32,
            left: left as i32,
            right: right as i32,
            top: top as i32,
        })
        .collect();
    area_outlines(&rects, &continents[..rects.len()], space, continent_at, &mut |r| {
        runs.push(crate::world::map_fields::EeMapTileRun { mStartX: r[0], mStartY: r[1], mEndX: r[2], mEndY: r[3] })
    });
}

// ---- the map's entry points (RTSMap.cpp)

/// The map's tiles and water as the edits use them besides its terrain (`EEMap`'s, the game's).
pub trait MapTiles {
    /// `GetTile(x, y) != NULL`
    fn has_tile(&self, x: u32, y: u32) -> bool;
    /// the tile's `mHeight` set, then `PlaceUnitOnGround` of each unit on it
    fn settle_tile(&mut self, x: u32, y: u32, height: f32);
    /// `UpdateWater(x, y)`
    fn update_water(&mut self, x: i32, y: i32);
}

/// The map's terrain and its tiles, as the edits see them.
struct Edit<'a, M> {
    tiles: &'a mut M,
    terrain: &'a mut TerrainField,
}

impl<M: MapTiles> Terrain for Edit<'_, M> {
    fn valid_point(&self, x: u32, y: u32) -> bool {
        self.terrain.is_valid_point(x, y)
    }
    fn valid_tile(&self, x: u32, y: u32) -> bool {
        self.terrain.is_valid_tile(x, y)
    }
    fn z(&self, x: u32, y: u32) -> f32 {
        self.terrain.z(x, y)
    }
    fn set_z(&mut self, x: u32, y: u32, z: f32) {
        self.terrain.set_z(x, y, z)
    }
    fn set_water(&mut self, x: u32, y: u32, water: bool) {
        self.terrain.set_is_water(x, y, water)
    }
    fn vertex_normal(&mut self, x: u32, y: u32) {
        self.terrain.compute_vertex_normal(x, y)
    }
    fn shorelines(&mut self, x: u32, y: u32) {
        self.terrain.compute_shorelines(x, y)
    }
    fn has_tile(&self, x: u32, y: u32) -> bool {
        self.tiles.has_tile(x, y)
    }
    fn settle_tile(&mut self, x: u32, y: u32, height: f32) {
        self.tiles.settle_tile(x, y, height)
    }
    fn update_water(&mut self, x: i32, y: i32) {
        self.tiles.update_water(x, y)
    }
}

/// `RTSMap::Raise` with its four in/out bounds (left, right, top, bottom) over the map's terrain and tiles.
#[allow(clippy::too_many_arguments)]
pub fn raise_terrain(
    tiles: &mut impl MapTiles,
    terrain: &mut TerrainField,
    fields: &mut EeUnitsRtsMapFields,
    bounds: &mut [i32; 4],
    height: f32,
    slope: f32,
    edge_height: f32,
    edge_slope: f32,
    raise_first: bool,
) {
    raise(&mut Edit { tiles, terrain }, fields, bounds, height, slope, edge_height, edge_slope, raise_first);
}

/// `EEMap::IsAreaOnMap`: the radius's diagonal (`sqrt(r * r * 2.0)` as a float, floored after + 0.5) reaches a tile
/// on each of the four sides (asked left, right, up, down; the coordinates wrap as the C++'s unsigned ones).
pub fn area_on_map(t: &impl Terrain, at: (u32, u32), radius: u32) -> bool {
    let (x, y) = at;
    let diagonal = ((radius.wrapping_mul(radius)) as f64 * 2.0).sqrt() as f32;
    let r = um::floor_unsigned(diagonal + 0.5) as u32;
    t.has_tile(x.wrapping_sub(r), y)
        && t.has_tile(x.wrapping_add(r), y)
        && t.has_tile(x, y.wrapping_sub(r))
        && t.has_tile(x, y.wrapping_add(r))
}

struct ReadMesh<'a, F> {
    mesh: &'a TerrainField,
    has_tile: F,
}

impl<F: Fn(u32, u32) -> bool> Terrain for ReadMesh<'_, F> {
    fn valid_point(&self, x: u32, y: u32) -> bool {
        self.mesh.is_valid_point(x, y)
    }
    fn valid_tile(&self, x: u32, y: u32) -> bool {
        self.mesh.is_valid_tile(x, y)
    }
    fn z(&self, x: u32, y: u32) -> f32 {
        self.mesh.z(x, y)
    }
    fn set_z(&mut self, _: u32, _: u32, _: f32) {}
    fn set_water(&mut self, _: u32, _: u32, _: bool) {}
    fn vertex_normal(&mut self, _: u32, _: u32) {}
    fn shorelines(&mut self, _: u32, _: u32) {}
    fn has_tile(&self, x: u32, y: u32) -> bool {
        (self.has_tile)(x, y)
    }
    fn settle_tile(&mut self, _: u32, _: u32, _: f32) {}
    fn update_water(&mut self, _: i32, _: i32) {}
}

/// `RTSMap::GetNumRaisedCorners`.
pub fn terrain_raised_corners(mesh: &TerrainField, has_tile: impl Fn(u32, u32) -> bool, x: u32, y: u32) -> i32 {
    raised_corners(&ReadMesh { mesh, has_tile }, x, y)
}

/// `RTSMap::IsTileFlat` (`tile_size` is `mF1955F4`).
pub fn terrain_tile_flat(
    mesh: &TerrainField,
    has_tile: impl Fn(u32, u32) -> bool,
    tile_size: f32,
    x: u32,
    y: u32,
) -> bool {
    tile_flat(&ReadMesh { mesh, has_tile }, tile_size, x, y)
}

// ---- the line picks (GetTileOnLine 0x122ee8, GetLocationOnLine)

/// What a line pick asks of the map: its tiles and where the line meets the terrain.
pub trait LinePicks {
    /// `GetTile(x, y)` of a floored coordinate (a negative one wraps, off the map): 0 off the map
    fn tile(&self, x: i32, y: i32) -> usize;
    /// `mTerrainMesh.Intersects(line, distance)`
    fn terrain_hit(&self, line: &Ge3DLine) -> Option<f32>;
}

/// The water surface's hit (z = 0 between the line's start and its end) on a tile: the parameter and the point.
fn water_hit(map: &impl LinePicks, line: &Ge3DLine) -> Option<(f32, Ge3DPoint, usize)> {
    let t = line.solve_for_z(0.0).filter(|t| *t >= 0.0 && *t <= 1.0)?;
    let point = line.point_at(t);
    let tile = map.tile(um::floor(point.x) as i32, um::floor(point.y) as i32);
    (tile != 0).then_some((t, point, tile))
}

/// `GetTileOnLine(line, x, y, water)`: the tile the line meets the terrain on, or the water surface first when
/// asked; the tile (0: none) and the coordinates written (the water's when it found a tile, else the terrain hit's,
/// written before its tile is looked up; None when neither wrote them).
pub fn tile_on_line(map: &impl LinePicks, line: &Ge3DLine, hit_water: bool) -> (usize, Option<(i32, i32)>) {
    let water = if hit_water { water_hit(map, line) } else { None };
    let (mut tile, mut at) = match water {
        Some((_, point, tile)) => (tile, Some((um::floor(point.x) as i32, um::floor(point.y) as i32))),
        None => (0, None),
    };
    let Some(distance) = map.terrain_hit(line) else { return (tile, at) };
    if water.is_none_or(|(t, _, _)| distance < t) {
        let point = line.point_at(distance);
        let (x, y) = (um::floor(point.x) as i32, um::floor(point.y) as i32);
        at = Some((x, y));
        tile = map.tile(x, y);
    }
    (tile, at)
}

/// `GetLocationOnLine(line, location, water)`: as [`tile_on_line`] with the hit point written instead.
pub fn location_on_line(map: &impl LinePicks, line: &Ge3DLine, hit_water: bool) -> (usize, Option<Ge3DPoint>) {
    let water = if hit_water { water_hit(map, line) } else { None };
    let (mut tile, mut at) = match water {
        Some((_, point, tile)) => (tile, Some(point)),
        None => (0, None),
    };
    let Some(distance) = map.terrain_hit(line) else { return (tile, at) };
    if water.is_none_or(|(t, _, _)| distance < t) {
        let point = line.point_at(distance);
        at = Some(point);
        tile = map.tile(um::floor(point.x) as i32, um::floor(point.y) as i32);
    }
    (tile, at)
}

struct ReadLinePicks<'a, F> {
    mesh: &'a TerrainField,
    tile: F,
}

impl<F: Fn(i32, i32) -> usize> LinePicks for ReadLinePicks<'_, F> {
    fn tile(&self, x: i32, y: i32) -> usize {
        (self.tile)(x, y)
    }
    fn terrain_hit(&self, line: &Ge3DLine) -> Option<f32> {
        self.mesh.intersects_line(line)
    }
}

/// `RTSMap::GetTileOnLine`: the tile (0: none) and coordinates when hit.
pub fn terrain_tile_on_line(
    mesh: &TerrainField,
    tile: impl Fn(i32, i32) -> usize,
    line: &Ge3DLine,
    hit_water: bool,
) -> (usize, Option<(i32, i32)>) {
    tile_on_line(&ReadLinePicks { mesh, tile }, line, hit_water)
}

/// `RTSMap::GetLocationOnLine`: the tile (0: none) and hit point when hit.
pub fn terrain_location_on_line(
    mesh: &TerrainField,
    tile: impl Fn(i32, i32) -> usize,
    line: &Ge3DLine,
    hit_water: bool,
) -> (usize, Option<Ge3DPoint>) {
    location_on_line(&ReadLinePicks { mesh, tile }, line, hit_water)
}

#[cfg(test)]
#[path = "raise_tests.rs"]
mod tests;
