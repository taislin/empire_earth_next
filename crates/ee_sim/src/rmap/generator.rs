//! The steps of the generator (`CMU Map Generator.cpp`): start positions, land and water, flat areas, forests,
//! resources and shallows.

use crate::rmap::clumps::Clumps;
use crate::rmap::fractal;
use crate::rmap::grid::is_square_open;
use crate::rmap::map::{
    is_cell_set, Circle, Map, Player, Ring, Team, CHARACTERISTIC_EARTH_OR_MARS, OBJECT_COUNT, OBJECT_TREE,
    TEAM_INNER_NEUTRAL, TEAM_MOON, TEAM_OUTER_NEUTRAL,
};
use crate::rmap::math::{lrintf, sqrt, sqrt_u32, um_arctan2, um_cos, um_sin, Point, Rotation, Vector, HALF_PI, TWO_PI};
use crate::rmap::points::{find_closest_point, place_point_on_ring, place_points_on_ring, relax_points, spread_points};
use crate::rmap::resources::{
    can_place_resource, place_objects, place_player_objects, place_resources, place_spaced_objects,
};
use ee_base::util::EeUtilFractal;

const NEUTRAL_SCALE: f32 = 1.0;

/// The tile shares of `CMUCreateFlatMap` and `CMUCreateLandWaterMap`.
fn player_divisor(map: &Map) -> u32 {
    (map.players.len() as u32)
        .wrapping_sub(map.s.num_moons)
        .wrapping_sub(map.s.num_outer_neutrals)
        .wrapping_sub(map.s.num_inner_neutrals)
}

/// `CMUCreateFlatMap`: the flat area of every player, neutral and moon.
pub fn create_flat_map(map: &mut Map) {
    let water_share = map.s.outer_neutral_percent_land;
    let land_share = map.s.inner_neutral_percent_land;
    let rest = 1.0f32 - map.s.outer_neutral_percent_land - map.s.inner_neutral_percent_land;
    let tiles = lrintf(map.s.tile_count as f32 * map.s.percent_land) as u32;
    let tile_count = tiles as f32;
    let player_tiles = lrintf(tile_count * rest * map.s.player_percent_flat / player_divisor(map) as i32 as f32) as u32;
    let land_tiles =
        lrintf(tile_count * land_share * map.s.inner_neutral_percent_flat / map.s.num_inner_neutrals as f32) as u32;
    let water_tiles =
        lrintf(tile_count * water_share * map.s.outer_neutral_percent_flat / map.s.num_outer_neutrals as f32) as u32;
    let neutral_tiles = map.s.moon_size.wrapping_mul(map.s.moon_size);
    for i in 0..map.players.len() {
        let p = &map.players[i];
        let (count, spread, total) = if p.is_neutral {
            if p.is_moon {
                (1, 0.8f32, neutral_tiles)
            } else if p.is_outer {
                (map.s.outer_neutral_flat_clumps, map.s.outer_neutral_flat_chaos, water_tiles)
            } else {
                (map.s.inner_neutral_flat_clumps, map.s.inner_neutral_flat_chaos, land_tiles)
            }
        } else {
            (map.s.player_flat_clumps, map.s.player_flat_chaos, player_tiles)
        };
        let target = total / count;
        let distance = lrintf(sqrt_u32(target)) as u32;
        let distances = vec![distance; count as usize];
        let (owner, flag, position) = (p.index as i32, p.is_neutral, p.position);
        let mut clumps = Clumps::new_flat(map, distances, count, spread, target, owner, flag);
        clumps.begin(map, position);
        clumps.generate(map);
    }
}

/// `CMUCreateLandWaterMap`, with `CreatePlayerClumps` choosing the land or island grower: every owner's land mass,
/// one step of each owner in turn until none grows.
pub fn create_land_water_map(map: &mut Map) {
    // "Age of AI" shapes its own continents (the borrowed script's clumps make a Continental map).
    if map.aoi {
        aoi_land(map);
        return;
    }
    let player_count = map.players.len();
    if map.clump_circles.is_empty() {
        map.clump_circles.resize(player_count, Vec::<Circle>::new());
    }
    let water_share = map.s.outer_neutral_percent_land;
    let land_share = map.s.inner_neutral_percent_land;
    let rest = 1.0f32 - map.s.outer_neutral_percent_land - map.s.inner_neutral_percent_land;
    let tiles = lrintf((map.s.landfill_percentage + map.s.percent_land) * map.s.tile_count as f32) as u32;
    let tile_count = tiles as f32;
    let player_tiles = lrintf(tile_count * rest / player_divisor(map) as f32) as u32;
    let land_tiles = lrintf(tile_count * land_share / map.s.num_inner_neutrals as f32) as u32;
    let water_tiles = lrintf(tile_count * water_share / map.s.num_outer_neutrals as f32) as u32;
    let neutral_tiles = map.s.moon_size.wrapping_mul(map.s.moon_size);
    let mut clumps = Vec::with_capacity(player_count);
    for i in 0..player_count {
        let p = &map.players[i];
        let (is_neutral, position) = (p.is_neutral, p.position);
        let (total, count, spread) = if p.is_neutral {
            if p.is_moon {
                (neutral_tiles, 1, 0.8f32)
            } else if p.is_outer {
                (water_tiles, map.s.outer_neutral_land_clumps, map.s.outer_neutral_land_chaos)
            } else {
                (land_tiles, map.s.inner_neutral_land_clumps, map.s.inner_neutral_land_chaos)
            }
        } else {
            (player_tiles, map.s.player_land_clumps, map.s.player_land_chaos)
        };
        let target = total / count;
        let distance = lrintf(sqrt_u32(target)) as u32;
        let distances = vec![distance; count as usize];
        // CreatePlayerClumps: the grower's target is the total over the clump count again
        let mut clump = Clumps::new_land(map, distances, count, spread, total / count, i as u32, is_neutral);
        clump.begin(map, position);
        clumps.push(clump);
    }
    let rounds = map.s.max_iterations_clump_growth.wrapping_mul(map.s.max_iterations_clump_growth) as u32;
    let mut k = 0u32;
    while k < rounds {
        let mut growing = false;
        for clump in clumps.iter_mut() {
            growing = clump.step(map) || growing;
        }
        if !growing {
            break;
        }
        k += 1;
    }
    for (i, clump) in clumps.iter().enumerate() {
        map.players[i].clump_centers.clear();
        for j in 0..clump.clump_count as usize {
            if clump.sizes[j] > 0 {
                map.players[i].clump_centers.push(clump.centers[j]);
            }
        }
    }
    for (i, clump) in clumps.iter().enumerate() {
        let player = &mut map.players[i];
        player.tile_count = clump.total_size() as i32;
        player.tiles = clump.placed.clone();
        if player.is_neutral {
            continue;
        }
        for tile in &player.tiles {
            let distance = player.position.distance_to_squared(*tile);
            if distance > player.radius {
                player.radius = distance;
            }
        }
        player.radius = sqrt(player.radius);
    }
}

/// A smooth sample of a coarse fractal (`EeUtilFractal` of `dim` values a side): bilinear with a smoothstep weight,
/// wrapping at the edges. The "Age of AI" coastline and biome noise.
pub(crate) fn aoi_noise(f: &EeUtilFractal, dim: u32, x: f32, y: f32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let x0 = (fx as i64).rem_euclid(dim as i64) as u32;
    let y0 = (fy as i64).rem_euclid(dim as i64) as u32;
    let x1 = (x0 + 1) % dim;
    let y1 = (y0 + 1) % dim;
    let tx = x - fx;
    let ty = y - fy;
    let tx = tx * tx * (3.0 - 2.0 * tx);
    let ty = ty * ty * (3.0 - 2.0 * ty);
    let a = f.value(x0, y0) * (1.0 - tx) + f.value(x1, y0) * tx;
    let b = f.value(x0, y1) * (1.0 - tx) + f.value(x1, y1) * tx;
    a * (1.0 - ty) + b * ty
}

/// A deterministic 0..1 value for a cell (`lattice noise`): the river's drift.
pub(crate) fn aoi_hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ seed;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// The "Age of AI" layout option clamped (Grille's numbering): 0 two continents, 1 one continent, 2 the old and the
/// new world, 3 the donut, 4 the archipelago, 5 one landmass, 6 land with lakes. 7 (planets) and 8 (a new planet) need
/// the game's space maps, which place their own bodies, so they fall back to two continents and the new world here.
pub(crate) fn aoi_layout(opts: [i32; 5]) -> i32 {
    // the layout is the low digit; the start's resource preset rides above it (`layout + 9 * (preset + 1)`)
    opts[0].rem_euclid(9)
}

/// The start's own resource preset (`map_start_resources`, -1 when the file sets none): packed in the layout slot as
/// `layout + 9 * (preset + 1)`, 0 none .. 4 lots.
pub(crate) fn aoi_start_resources(opts: [i32; 5]) -> i32 {
    (opts[0] / 9).rem_euclid(6) - 1
}

/// The start's own resources of the preset `level` (upstream `preset`: forage, gold, iron, stone, herds, forests):
/// the per-player counts of `resource_per_player` and the start's forests. A level 0 start has none.
pub(crate) fn aoi_start_resources_apply(s: &mut crate::rmap::map::Settings, level: i32) {
    const PRESET: [[i32; 6]; 5] =
        [[0, 0, 0, 0, 0, 0], [1, 0, 0, 0, 1, 3], [2, 1, 1, 0, 1, 3], [2, 2, 2, 1, 1, 3], [2, 3, 3, 2, 1, 3]];
    let p = PRESET[level.clamp(0, 4) as usize];
    s.resource_per_player[crate::rmap::map::OBJECT_STONE as usize] = p[3];
    s.resource_per_player[crate::rmap::map::OBJECT_GOLD as usize] = p[1];
    s.resource_per_player[6] = p[2]; // iron
    s.resource_per_player[3] = p[0]; // forage
    s.resource_per_player[4] = p[4]; // herds
    s.forests_per_player = p[5] as u32;
}

/// The land amount (0..4) as upstream's `land` table: 0.6, 0.8, 1, 1.15, 1.3. The hills amount (0..2) rides in
/// the same slot as `land + 5 * hills`.
pub(crate) fn aoi_land_scale(opts: [i32; 5]) -> f32 {
    [0.6f32, 0.8, 1.0, 1.15, 1.3][opts[2].rem_euclid(5) as usize]
}

/// The hill lands' amount (0..2), packed in the land slot as `land + 5 * hills`.
pub(crate) fn aoi_hills_opt(opts: [i32; 5]) -> i32 {
    (opts[2] / 5).rem_euclid(3)
}

/// The erosion's amount (0..2), packed above the hills as `land + 5 * (hills + 3 * erosion)`.
pub(crate) fn aoi_erosion_opt(opts: [i32; 5]) -> i32 {
    (opts[2] / 15).rem_euclid(3)
}

/// The climate (0 cold .. 2 hot) and its zones (0 north to south, 1 poles, 2 mixed), packed in `opts[3]` as
/// `climate + 3 * zones`.
pub(crate) fn aoi_climate(opts: [i32; 5]) -> (i32, i32) {
    (opts[3].rem_euclid(3), (opts[3] / 3).rem_euclid(3))
}

/// The swamps' amount (0..2), packed above the climate zones as `climate + 3 * zones + 9 * swamps`.
pub(crate) fn aoi_swamps_opt(opts: [i32; 5]) -> i32 {
    (opts[3] / 9).rem_euclid(3)
}

/// The start citizens' arrangement (0 the borrowed script's ring, 1 the crescent round the Capitol), packed above
/// the swamps as `climate + 3 * zones + 9 * swamps + 27 * citizens + 81 * nomads`.
pub(crate) fn aoi_citizens_opt(opts: [i32; 5]) -> i32 {
    (opts[3] / 27).rem_euclid(3)
}

/// A nomad start (no Capitol; the citizens anywhere on the start's own land), packed above the crescent.
pub(crate) fn aoi_nomads_opt(opts: [i32; 5]) -> i32 {
    (opts[3] / 81).rem_euclid(2)
}

/// The start kind (upstream `map_start`): 0 Capitol, 1 town (not made yet), 2 nomads, 3 landfall, 4 planetfall
/// (not made yet), packed above the start's resource preset as `layout + 9 * (preset + 1) + 54 * kind`.
pub(crate) fn aoi_start_kind(opts: [i32; 5]) -> i32 {
    let kind = (opts[0] / 54).rem_euclid(5);
    // a `start_nomads` option without `start_kind` packed the nomads in opts[3], not opts[0]
    if kind == 0 && aoi_nomads_opt(opts) != 0 {
        2
    } else {
        kind
    }
}

/// A citizen `k`'s place in the crescent round the Capitol at `(px, py)` (upstream `mg_start_capitol`): the camera's
/// side of the map (+x, -y), rows 0.45 tiles apart, the first 1.7 tiles off the Capitol's middle, the slots as far
/// apart along a row, filled from the middle out (a thick crescent that widens into the half ring).
pub(crate) fn aoi_start_slot(px: f32, py: f32, k: usize) -> Point {
    const PER_ROW: usize = 9;
    let row = k / PER_ROW;
    let j = k % PER_ROW;
    let radius = 1.7 + 0.45 * row as f32;
    // the camera's side: +x, -y (a half turn centred on it)
    let base = -0.7853982f32;
    let spread = 3.1415927f32;
    let t = if PER_ROW <= 1 { 0.5 } else { j as f32 / (PER_ROW - 1) as f32 };
    let angle = base + (t - 0.5) * spread;
    Point::new(px + um_cos(angle) * radius, py + um_sin(angle) * radius)
}

/// The rivers (0..2, more rivers), the lakes (0..2), the oases (0..2) and the fjords (0..2), packed in `opts[4]` as
/// `rivers + 3 * lakes + 9 * oases + 27 * fjords`.
pub(crate) fn aoi_lake_opts(opts: [i32; 5]) -> (i32, i32, i32, i32) {
    (opts[4].rem_euclid(3), (opts[4] / 3).rem_euclid(3), (opts[4] / 9).rem_euclid(3), (opts[4] / 27).rem_euclid(3))
}

/// A continent: an ellipse around a set of starts, its coast warped by [`aoi_noise`].
#[derive(Clone, Copy)]
struct AoiBlob {
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    bite: bool,
}

/// A planet: a round body round a set of starts (the planet layouts on a space map).
fn aoi_planet_blob(pts: &[Point], e: f32) -> AoiBlob {
    if pts.is_empty() {
        return AoiBlob { cx: e * 0.5, cy: e * 0.5, rx: e * 0.30, ry: e * 0.30, bite: false };
    }
    let x0 = pts.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let x1 = pts.iter().map(|p| p.x).fold(0.0f32, f32::max);
    let y0 = pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let y1 = pts.iter().map(|p| p.y).fold(0.0f32, f32::max);
    let r = (((x1 - x0) * 0.5).max((y1 - y0) * 0.5) + e * 0.06).max(e * 0.12);
    AoiBlob { cx: (x0 + x1) * 0.5, cy: (y0 + y1) * 0.5, rx: r, ry: r, bite: false }
}

/// "Age of AI": the land and the water. Two organic continents, one continent, an old world and a new one, an
/// archipelago, or a donut (per the options: `[layout, rotation, land, climate, rivers]`) laid out around the players' starts,
/// an islet around every other start (the borrowed script's neutrals) and dry ground under every player. It replaces
/// the borrowed script's
/// land clumps at the same point of the pipeline, so the height map, the shorelines, the cliffs, the textures, the
/// forests and the resources are all built on this shape; the old post-processing reshaped the mesh after they had
/// been made (trees and units in the sea, stale tile heights, no shorelines).
pub fn aoi_land(map: &mut Map) {
    let opts = map.aoi_opts;
    let extent = map.s.maximum_x as i32;
    if extent < 16 {
        return;
    }
    let e = extent as f32;
    let seed = map.s.seed;
    let land_scale = aoi_land_scale(opts);
    let layout = aoi_layout(opts);
    // a smooth coast: one fractal value per 8 cells, sampled bilinearly (the grids are powers of two)
    let dim = (((extent / 8) as u32) | 1).next_power_of_two().max(4);
    let mut coast = EeUtilFractal::new(dim);
    coast.compute(0.5, 1.0, seed ^ 0xA01F_C0A5);
    let noise_scale = dim as f32 / e;

    // the players' starts, split into the west and east halves of the map
    let mut west: Vec<Point> = Vec::new();
    let mut east: Vec<Point> = Vec::new();
    let mut all: Vec<Point> = Vec::new();
    for p in &map.players {
        if p.is_neutral {
            continue;
        }
        all.push(p.position);
        if p.position.x < e * 0.5 {
            west.push(p.position);
        } else {
            east.push(p.position);
        }
    }
    // a continent inscribed in a box across the map, its y range from its starts
    let box_blob = |pts: &[Point], x0: f32, x1: f32| -> AoiBlob {
        let (lo, hi) = if pts.is_empty() {
            (e * 0.35, e * 0.65)
        } else {
            (pts.iter().map(|p| p.y).fold(f32::INFINITY, f32::min), pts.iter().map(|p| p.y).fold(0.0f32, f32::max))
        };
        AoiBlob {
            cx: (x0 + x1) * 0.5,
            cy: (lo + hi) * 0.5,
            rx: ((x1 - x0) * 0.5).max(e * 0.04),
            ry: ((hi - lo) * 0.5 + e * 0.18).max(e * 0.30) * land_scale,
            bite: false,
        }
    };
    // the box of one half, widened to hold every start of it (and never past the channel)
    let half_box = |pts: &[Point], plain: (f32, f32), low: f32, high: f32| -> (f32, f32) {
        let a = pts.iter().map(|p| p.x).fold(f32::INFINITY, f32::min) - e * 0.04;
        let b = pts.iter().map(|p| p.x).fold(0.0f32, f32::max) + e * 0.04;
        (a.min(plain.0).max(low), b.max(plain.1).min(high))
    };
    let mut blobs: Vec<AoiBlob> = Vec::new();
    let mut hole: Option<AoiBlob> = None;
    let mut moons = 0;
    if !all.is_empty() {
        match layout {
            // the planets: two round bodies, each with a half's starts, a moon beside each, space between (a space
            // map's script)
            7 if map.s.is_space_map != 0 => {
                let mut planets = Vec::new();
                if west.is_empty() || east.is_empty() {
                    planets.push(aoi_planet_blob(&all, e));
                } else {
                    planets.push(aoi_planet_blob(&west, e));
                    planets.push(aoi_planet_blob(&east, e));
                }
                for b in planets.iter() {
                    blobs.push(*b);
                    let mr = (e * 0.10).max(4.0);
                    let off = b.rx + mr + e * 0.05;
                    // a moon beside it, the first of four sides that fits (the west planet's below, the east's above,
                    // then the map's sides)
                    for dir in [-1.5707964f32, 1.5707964f32, 3.1415927f32, 0.0f32] {
                        let (mx, my) = (b.cx + um_cos(dir) * off, b.cy + um_sin(dir) * off);
                        if mx - mr > e * 0.03 && mx + mr < e * 0.97 && my - mr > e * 0.03 && my + mr < e * 0.97 {
                            blobs.push(AoiBlob { cx: mx, cy: my, rx: mr, ry: mr, bite: false });
                            moons += 1;
                            break;
                        }
                    }
                }
            }
            // the new planet: one round body for everyone, a moon below it
            8 if map.s.is_space_map != 0 => {
                let b = aoi_planet_blob(&all, e);
                blobs.push(b);
                let mr = (e * 0.10).max(4.0);
                let off = b.rx + mr + e * 0.05;
                for dir in [-1.5707964f32, 1.5707964f32, 3.1415927f32, 0.0f32] {
                    let (mx, my) = (b.cx + um_cos(dir) * off, b.cy + um_sin(dir) * off);
                    if mx - mr > e * 0.03 && mx + mr < e * 0.97 && my - mr > e * 0.03 && my + mr < e * 0.97 {
                        blobs.push(AoiBlob { cx: mx, cy: my, rx: mr, ry: mr, bite: false });
                        moons += 1;
                        break;
                    }
                }
            }
            // one continent across the map
            1 => blobs.push(box_blob(&all, e * 0.08, e * 0.92)),
            // the archipelago: one island round each start, deep water between them
            4 => {
                for p in &all {
                    let r = e * 0.105;
                    blobs.push(AoiBlob { cx: p.x, cy: p.y, rx: r, ry: r, bite: false });
                }
            }
            // the donut: one wide continent round a central sea, the starts kept on the ring
            3 => {
                blobs.push(AoiBlob { cx: e * 0.5, cy: e * 0.5, rx: e * 0.70, ry: e * 0.70 * land_scale, bite: false });
                let nearest = all
                    .iter()
                    .map(|p| {
                        let (dx, dy) = (p.x - e * 0.5, p.y - e * 0.5);
                        (dx * dx + dy * dy).sqrt()
                    })
                    .fold(f32::INFINITY, f32::min);
                let r = (nearest * 0.55).min(e * 0.22);
                hole = Some(AoiBlob { cx: e * 0.5, cy: e * 0.5, rx: r, ry: r, bite: false });
            }
            // one wide landmass (the lakes layout carves its basins later, upstream's land with water in it)
            5 | 6 => blobs.push(AoiBlob {
                cx: e * 0.5,
                cy: e * 0.5,
                rx: e * 0.48,
                ry: (e * 0.48 * land_scale).clamp(e * 0.30, e * 0.55),
                bite: false,
            }),
            // the old world a wide strip, the new world a smaller one
            2 => {
                if west.is_empty() || east.is_empty() {
                    blobs.push(box_blob(&all, e * 0.08, e * 0.92));
                } else {
                    let (x0, x1) = half_box(&west, (e * 0.04, e * 0.47), 0.0, e * 0.49);
                    blobs.push(box_blob(&west, x0, x1));
                    let (x0, x1) = half_box(&east, (e * 0.63, e * 0.96), e * 0.61, e);
                    blobs.push(box_blob(&east, x0, x1));
                }
            }
            // two continents, one each side of an open channel (one continent when a side has no player)
            _ => {
                if west.is_empty() || east.is_empty() {
                    blobs.push(box_blob(&all, e * 0.08, e * 0.92));
                } else {
                    // the box edge past which the coast must not reach the channel
                    let edge = e * (0.5 - 0.075 / land_scale);
                    let (x0, x1) = half_box(&west, (e * 0.06, edge), 0.0, edge);
                    blobs.push(box_blob(&west, x0, x1));
                    let (x0, x1) = half_box(&east, (e - edge, e * 0.94), e - edge, e);
                    blobs.push(box_blob(&east, x0, x1));
                }
            }
        }
    }
    #[cfg(not(test))]
    if layout >= 7 {
        crate::rmap::object::debug_out(&format!(
            "Age of AI planets: space {} bodies {} moons {} starts {} + {} left/right\n",
            map.s.is_space_map,
            blobs.len(),
            moons,
            west.len(),
            east.len()
        ));
    }
    #[cfg(test)]
    let _ = moons;
    if blobs.is_empty() {
        blobs.push(AoiBlob { cx: e * 0.5, cy: e * 0.5, rx: e * 0.40, ry: e * 0.40, bite: false });
    }
    // an islet around every other start (the neutral players the borrowed script would have given islands); the
    // archipelago already has a full island round every player's start
    let ring_layout = layout == 4;
    let islands = blobs.len();
    for p in &map.players {
        if ring_layout && !p.is_neutral {
            continue;
        }
        // neutrals (and moons) get a slightly larger safe islet, so their towns and mines
        // are not squeezed onto a single tile (upstream: a start's yard and the ring round it)
        let radius = e * if p.is_neutral { 0.06 } else { 0.04 };
        blobs.push(AoiBlob { cx: p.position.x, cy: p.position.y, rx: radius, ry: radius, bite: false });
    }

    let n = map.s.grid_size + 1;
    let stride = n as usize;
    let mut owner = vec![0u32; stride * stride];
    for x in 0..=extent {
        for y in 0..=extent {
            let (ux, uy) = (x as u32, y as u32);
            if map.valid_tiles.get(ux, uy) == 0 {
                continue;
            }
            if let Some(h) = &hole {
                let (fx, fy) = ((x as f32 - h.cx) / h.rx, (y as f32 - h.cy) / h.ry);
                let f = fx * fx + fy * fy;
                if f < 1.0 {
                    continue;
                }
            }
            let warp = (aoi_noise(&coast, dim, x as f32 * noise_scale, y as f32 * noise_scale) - 0.5) * 0.55;
            let mut continent = f32::INFINITY;
            let mut island = f32::INFINITY;
            let mut bitten = false;
            for (bi, b) in blobs.iter().enumerate() {
                let (fx, fy) = ((x as f32 - b.cx) / b.rx, (y as f32 - b.cy) / b.ry);
                let f = fx * fx + fy * fy;
                if bi < islands {
                    if b.bite {
                        if f < 1.0 {
                            bitten = true;
                        }
                    } else if f < continent {
                        continent = f;
                    }
                } else if f < island {
                    island = f;
                }
            }
            if bitten {
                continue;
            }
            if !(island + warp < 1.0) && continent + warp >= 1.0 {
                continue;
            }
            // the nearest player's land
            let mut best = 0u32;
            let mut best_d = f32::INFINITY;
            for (pi, p) in map.players.iter().enumerate() {
                let (dx, dy) = (p.position.x - x as f32, p.position.y - y as f32);
                let d = dx * dx + dy * dy;
                if d < best_d {
                    best_d = d;
                    best = pi as u32;
                }
            }
            owner[x as usize * stride + y as usize] = best + 1;
        }
    }
    // rotation (opts[1]): -1 picks one from the seed; 0..3 rotate the whole land mask that many
    // quarter turns, so a "two continents" map can run north/south as well (upstream mg_layout)
    let mut rot = opts[1];
    if rot < 0 {
        rot = ((map.s.seed >> 5) & 3) as i32;
    }
    rot = rot.clamp(0, 3);
    if rot != 0 {
        let mut rotated = vec![0u32; stride * stride];
        for x in 0..=extent {
            for y in 0..=extent {
                let (rx, ry) = match rot {
                    1 => (extent - y, x),
                    2 => (extent - x, extent - y),
                    _ => (y, extent - x),
                };
                rotated[rx as usize * stride + ry as usize] = owner[x as usize * stride + y as usize];
            }
        }
        owner = rotated;
    }
    // dry ground under every start (a disc, so the flat area is land): applied AFTER rotation so the
    // start's land follows the rotated mask and the start stays dry
    for (pi, p) in map.players.iter().enumerate() {
        let (px, py) = (p.position.x as i32, p.position.y as i32);
        for dy in -6..=6 {
            for dx in -6..=6 {
                if dx * dx + dy * dy > 36 {
                    continue;
                }
                let (x, y) = (px + dx, py + dy);
                if x < 0 || y < 0 || x > extent || y > extent {
                    continue;
                }
                if map.valid_tiles.get(x as u32, y as u32) == 0 {
                    continue;
                }
                owner[x as usize * stride + y as usize] = pi as u32 + 1;
                map.flat_tiles.set(x as u32, y as u32, 1);
            }
        }
    }
    // the mask, and every player's land for its forests and resources
    let mut tiles_by_player: Vec<Vec<Point>> = vec![Vec::new(); map.players.len()];
    for x in 0..=extent {
        for y in 0..=extent {
            let (ux, uy) = (x as u32, y as u32);
            if map.valid_tiles.get(ux, uy) == 0 {
                continue;
            }
            let o = owner[x as usize * stride + y as usize];
            if o == 0 {
                map.tiles.set(ux, uy, 0);
                continue;
            }
            let pi = o as usize - 1;
            let p = &map.players[pi];
            let value = if p.is_neutral {
                let mut v = (p.index & 0x3ff).wrapping_add(0x400);
                if p.is_moon {
                    v |= 0x8000;
                }
                v
            } else {
                p.index.wrapping_add(1)
            };
            map.tiles.set(ux, uy, value);
            tiles_by_player[pi].push(Point::new(x as f32, y as f32));
        }
    }
    for (pi, p) in map.players.iter_mut().enumerate() {
        let mut tiles = std::mem::take(&mut tiles_by_player[pi]);
        let count = tiles.len();
        // forest centres spread through the player's land (they start a free radius away from each)
        let mut centers = Vec::with_capacity(4);
        centers.push(p.position);
        if count > 0 {
            for k in 1..4 {
                centers.push(tiles[count * k / 4]);
            }
        }
        p.radius = sqrt(tiles.iter().map(|t| p.position.distance_to_squared(*t)).fold(0.0f32, f32::max));
        p.tile_count = count as i32;
        p.tiles.clear();
        p.tiles.append(&mut tiles);
        p.clump_centers = centers;
    }
}

/// "Age of AI": a meandering river down each continent, with fords. Carved into the height grid after the smoothing
/// and before it reaches the mesh (its depth in elevation units: the sea level is the land threshold), so the water,
/// the water tiles and the shorelines are the map's own; the rest of the map is built on them.
pub fn aoi_rivers(map: &mut Map) {
    if map.s.is_space_map != 0 {
        return;
    }
    let opts = map.aoi_opts;
    let (rivers, _lakes, _oases, _fjords) = aoi_lake_opts(opts);
    if rivers <= 0 {
        return;
    }
    let layout = aoi_layout(opts);
    // rivers only make sense on the continent layouts (the archipelago's islets are too small)
    if layout == 4 {
        return;
    }
    let extent = map.s.maximum_x as i32;
    if extent < 32 {
        return;
    }
    let e = extent as f32;
    let range = (map.s.max_int_elevation.wrapping_sub(map.s.min_int_elevation)) as f32;
    if range <= 0.0 {
        return;
    }
    // the sea level in height units (0 in elevation units): carve the river below this so it becomes water
    let sea = -(map.s.min_int_elevation as f32 / range);
    // one elevation unit below the sea: the mesh's water, and deep enough that `ApplyHeights` keeps it
    let deep = sea - 1.0 / range;
    let mut west = Vec::new();
    let mut east = Vec::new();
    for p in &map.players {
        if p.is_neutral {
            continue;
        }
        if p.position.x < e * 0.5 {
            west.push(p.position.x);
        } else {
            east.push(p.position.x);
        }
    }
    let mean = |v: &[f32], fallback: f32| {
        if v.is_empty() {
            fallback
        } else {
            v.iter().sum::<f32>() / v.len() as f32
        }
    };
    let centres: Vec<f32> = match layout {
        1 => vec![e * 0.5],
        2 => vec![mean(&west, e * 0.30), mean(&east, e * 0.80)],
        _ => vec![mean(&west, e * 0.25), mean(&east, e * 0.75)],
    };
    let per = if rivers >= 2 { 2 } else { 1 };
    for centre in centres {
        for k in 0..per {
            let offset = (k as f32 - (per as f32 - 1.0) * 0.5) * e * 0.10;
            aoi_carve_river(map, centre + offset, extent, map.s.seed, deep);
        }
    }
}

/// One river: a line down `centre` that drifts by a cell every four rows, three rows of ford every eighteen, never
/// through a player's flat area. Carves two cells wide (one tile) into the height grid and marks its water tiles.
fn aoi_carve_river(map: &mut Map, start: f32, extent: i32, seed: u32, deep: f32) {
    let e = extent as f32;
    // stay on the river's continent
    let low = (start - e * 0.12).max(2.0) as i32;
    let high = (start + e * 0.12).min(e - 2.0) as i32;
    let mut rx = start.round() as i32;
    for y in 0..=extent {
        if y % 4 == 0 {
            let drift = aoi_hash(0, y / 4, seed ^ 0xA01F_21FE);
            if drift < 0.40 {
                rx -= 1;
            } else if drift > 0.60 {
                rx += 1;
            }
            rx = rx.clamp(low, high);
        }
        // a ford every eighteen rows: three rows left standing
        if y % 18 < 3 {
            continue;
        }
        if map
            .players
            .iter()
            .any(|p| !p.is_neutral && (p.position.x - rx as f32).abs() <= 6.0 && (p.position.y - y as f32).abs() <= 6.0)
        {
            continue;
        }
        for dx in 0..2 {
            let (ux, uy) = ((rx + dx) as u32, y as u32);
            if map.valid_tiles.get(ux, uy) == 0 || map.tiles.get(ux, uy) & 0x7fff == 0 {
                continue;
            }
            map.heights.set(ux, uy, deep);
            // the tiles touching these cells are water (the same rule as `ApplyHeights`: any low corner)
            for tx in (rx + dx - 1)..=(rx + dx) {
                for ty in (y - 1)..=y {
                    if tx < 0 || ty < 0 || tx > extent || ty > extent {
                        continue;
                    }
                    if map.valid_tiles.get(tx as u32, ty as u32) == 0 {
                        continue;
                    }
                    map.tiles.set(tx as u32, ty as u32, 0);
                }
            }
        }
    }
}

/// "Age of AI": the lakes layout's basins (upstream `mg_lakes`): small round lakes scattered over the land, each
/// lowered below the sea and marked as water, never through a player's start. Called after the rivers, so a lake
/// is the map's own water like a river is.
pub fn aoi_lakes(map: &mut Map) {
    if map.s.is_space_map != 0 {
        return;
    }
    let opts = map.aoi_opts;
    let (_rivers, lakes, _oases, _fjords) = aoi_lake_opts(opts);
    if aoi_layout(opts) != 6 {
        return;
    }
    let extent = map.s.maximum_x as i32;
    if extent < 32 {
        return;
    }
    let range = (map.s.max_int_elevation.wrapping_sub(map.s.min_int_elevation)) as f32;
    if range <= 0.0 {
        return;
    }
    let sea = -(map.s.min_int_elevation as f32 / range);
    let deep = sea - 1.0 / range;
    let count = 3 + lakes * 4;
    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
    let mut k = 0;
    let mut made = 0;
    // a bounded search: a basin that finds no room is skipped
    while made < count && k < count * 4 {
        k += 1;
        let mut at: Option<(i32, i32, i32)> = None;
        for attempt in 0..12 {
            let hx = aoi_hash(k, attempt, map.s.seed ^ 0xA01F_4EA7);
            let hy = aoi_hash(attempt, k, map.s.seed ^ 0xA01F_4EA8);
            let cx = (extent as f32 * (0.12 + 0.76 * hx)) as i32;
            let cy = (extent as f32 * (0.12 + 0.76 * hy)) as i32;
            let r = 3 + (aoi_hash(k, 100 + attempt, map.s.seed ^ 0xA01F_4EA9) * 4.0) as i32;
            if cx - r < 1 || cy - r < 1 || cx + r >= extent || cy + r >= extent {
                continue;
            }
            if map.tiles.get(cx as u32, cy as u32) & 0x7fff == 0 {
                continue;
            }
            // clear of the starts and of the lakes already made
            let clear = map.players.iter().all(|p| {
                let (dx, dy) = (p.position.x - cx as f32, p.position.y - cy as f32);
                p.is_neutral || (dx * dx + dy * dy).sqrt() >= r as f32 + 8.0
            });
            if !clear {
                continue;
            }
            let apart = placed.iter().all(|&(px, py, pr)| {
                let (dx, dy) = (px - cx as f32, py - cy as f32);
                (dx * dx + dy * dy).sqrt() >= pr + r as f32 + 2.0
            });
            if !apart {
                continue;
            }
            at = Some((cx, cy, r));
            break;
        }
        let Some((cx, cy, r)) = at else { continue };
        let rf = r as f32;
        // the basin: the heights fall to the sea at the rim and below it in the middle
        for dy in -r..=r {
            for dx in -r..=r {
                let d = ((dx * dx + dy * dy) as f32).sqrt() / rf;
                if d > 1.0 {
                    continue;
                }
                let (x, y) = (cx + dx, cy + dy);
                let (ux, uy) = (x as u32, y as u32);
                if map.valid_tiles.get(ux, uy) == 0 || map.flat_tiles.get(ux, uy) != 0 {
                    continue;
                }
                if map.tiles.get(ux, uy) & 0x7fff == 0 {
                    continue;
                }
                // a smooth falloff, deep in the middle
                let t = (1.0 - d).clamp(0.0, 1.0);
                let smooth = t * t * (3.0 - 2.0 * t);
                let want = deep + (sea - deep) * (1.0 - smooth);
                let h = map.heights.get(ux, uy);
                map.heights.set(ux, uy, h.min(want).max(deep));
            }
        }
        // the water itself and the tiles touching it (the river's rule: any low corner)
        for dy in -r..=r {
            for dx in -r..=r {
                let d = ((dx * dx + dy * dy) as f32).sqrt() / rf;
                if d > 0.75 {
                    continue;
                }
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 || x > extent || y > extent {
                    continue;
                }
                if map.valid_tiles.get(x as u32, y as u32) == 0 {
                    continue;
                }
                map.tiles.set(x as u32, y as u32, 0);
                for tx in (x - 1)..=x {
                    for ty in (y - 1)..=y {
                        if tx < 0 || ty < 0 || tx > extent || ty > extent {
                            continue;
                        }
                        if map.valid_tiles.get(tx as u32, ty as u32) == 0 {
                            continue;
                        }
                        map.tiles.set(tx as u32, ty as u32, 0);
                    }
                }
            }
        }
        placed.push((cx as f32, cy as f32, rf));
        made += 1;
    }
}

/// "Age of AI": oases (upstream `mg_oasis`): small water discs in the hot, dry end of the map, clear of the starts
/// and of the lakes. Carved after the rivers and the lakes, before the mesh, so the water is the map's own.
pub fn aoi_oases(map: &mut Map) {
    if map.s.is_space_map != 0 {
        return;
    }
    let opts = map.aoi_opts;
    let (_rivers, _lakes, oases, _fjords) = aoi_lake_opts(opts);
    if oases <= 0 {
        return;
    }
    let extent = map.s.maximum_x as i32;
    if extent < 32 {
        return;
    }
    let range = (map.s.max_int_elevation.wrapping_sub(map.s.min_int_elevation)) as f32;
    if range <= 0.0 {
        return;
    }
    let sea = -(map.s.min_int_elevation as f32 / range);
    let deep = sea - 1.0 / range;
    // the biome temperature is 1 - y/e: the hot end is the small y
    let hot = (extent / 3).max(4);
    let count = 3 + oases * 4;
    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
    let mut made = 0;
    let mut k = 0;
    while made < count && k < count * 4 {
        k += 1;
        let mut at: Option<(i32, i32, i32)> = None;
        for attempt in 0..10 {
            let hx = aoi_hash(k, attempt, map.s.seed ^ 0xA01F_05A1);
            let hy = aoi_hash(attempt, k, map.s.seed ^ 0xA01F_05A2);
            let cx = (extent as f32 * (0.08 + 0.84 * hx)) as i32;
            let cy = (hot as f32 * (0.10 + 0.80 * hy)) as i32;
            let r = 2 + (aoi_hash(k, 50 + attempt, map.s.seed ^ 0xA01F_05A3) * 2.0) as i32;
            if cx - r < 1 || cy - r < 1 || cx + r >= extent || cy + r >= extent {
                continue;
            }
            if map.tiles.get(cx as u32, cy as u32) & 0x7fff == 0 {
                continue;
            }
            let clear = map.players.iter().all(|p| {
                let (dx, dy) = (p.position.x - cx as f32, p.position.y - cy as f32);
                p.is_neutral || (dx * dx + dy * dy).sqrt() >= r as f32 + 6.0
            });
            if !clear {
                continue;
            }
            let apart = placed.iter().all(|&(px, py, pr)| {
                let (dx, dy) = (px - cx as f32, py - cy as f32);
                (dx * dx + dy * dy).sqrt() >= pr + r as f32 + 8.0
            });
            if !apart {
                continue;
            }
            at = Some((cx, cy, r));
            break;
        }
        let Some((cx, cy, r)) = at else { continue };
        let rf = r as f32;
        for dy in -r..=r {
            for dx in -r..=r {
                let d = ((dx * dx + dy * dy) as f32).sqrt() / rf;
                if d > 1.0 {
                    continue;
                }
                let (x, y) = (cx + dx, cy + dy);
                let (ux, uy) = (x as u32, y as u32);
                if map.valid_tiles.get(ux, uy) == 0 || map.flat_tiles.get(ux, uy) != 0 {
                    continue;
                }
                let t = (1.0 - d).clamp(0.0, 1.0);
                let smooth = t * t * (3.0 - 2.0 * t);
                let want = deep + (sea - deep) * (1.0 - smooth);
                let h = map.heights.get(ux, uy);
                map.heights.set(ux, uy, h.min(want).max(deep));
            }
        }
        for dy in -r..=r {
            for dx in -r..=r {
                let d = ((dx * dx + dy * dy) as f32).sqrt() / rf;
                if d > 0.7 {
                    continue;
                }
                let (x, y) = (cx + dx, cy + dy);
                if x < 0 || y < 0 || x > extent || y > extent {
                    continue;
                }
                if map.valid_tiles.get(x as u32, y as u32) == 0 {
                    continue;
                }
                map.tiles.set(x as u32, y as u32, 0);
                for tx in (x - 1)..=x {
                    for ty in (y - 1)..=y {
                        if tx < 0 || ty < 0 || tx > extent || ty > extent {
                            continue;
                        }
                        if map.valid_tiles.get(tx as u32, ty as u32) == 0 {
                            continue;
                        }
                        map.tiles.set(tx as u32, ty as u32, 0);
                    }
                }
            }
        }
        placed.push((cx as f32, cy as f32, rf));
        made += 1;
    }
}

/// "Age of AI": swamps (upstream `mg_swamp`): a marsh where the land is hot and wet - the ground let down to just
/// over the water and broken by shallow pools (the game wades them), clear of the starts and of the other water. The
/// biome paint reads the moisture, so the marsh keeps its own ground.
pub fn aoi_swamps(map: &mut Map) -> usize {
    if map.s.is_space_map != 0 {
        return 0;
    }
    let opts = map.aoi_opts;
    let swamps = aoi_swamps_opt(opts);
    if swamps <= 0 || aoi_layout(opts) == 4 {
        return 0;
    }
    let extent = map.s.maximum_x as i32;
    if extent < 32 {
        return 0;
    }
    let range = (map.s.max_int_elevation.wrapping_sub(map.s.min_int_elevation)) as f32;
    if range <= 0.0 {
        return 0;
    }
    let sea = -(map.s.min_int_elevation as f32 / range);
    let marsh = sea + 0.10 / range;
    let pool = sea - 0.35 / range; // shallows: under the water, within the game's 0.75
                                   // the biomes' moisture, one value per 8 cells
    let dim = (((extent / 8) as u32) | 1).next_power_of_two().max(4);
    let mut moisture = EeUtilFractal::new(dim);
    moisture.compute(0.5, 1.0, map.s.seed ^ 0xA01F_0003);
    let noise_scale = dim as f32 / extent as f32;
    let count = 2 + swamps * 2;
    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
    let mut made = 0;
    let mut k = 0;
    while made < count && k < count * 6 {
        k += 1;
        let mut at: Option<(i32, i32, i32)> = None;
        for attempt in 0..12 {
            let hx = aoi_hash(k, attempt, map.s.seed ^ 0xA01F_5AA1);
            let hy = aoi_hash(attempt, k, map.s.seed ^ 0xA01F_5AA2);
            let cx = (extent as f32 * (0.10 + 0.80 * hx)) as i32;
            let cy = (extent as f32 * (0.10 + 0.80 * hy)) as i32;
            let r = 8 + (aoi_hash(k, 40 + attempt, map.s.seed ^ 0xA01F_5AA3) * 5.0) as i32;
            if cx - r < 1 || cy - r < 1 || cx + r >= extent || cy + r >= extent {
                continue;
            }
            // hot (the small y) and wet (the moisture noise)
            let hot = 1.0 - cy as f32 / extent as f32;
            let wet = aoi_noise(&moisture, dim, cx as f32 * noise_scale, cy as f32 * noise_scale);
            if hot < 0.55 || wet < 0.55 {
                continue;
            }
            let mut dry_land = true;
            for dy in (-r..=r).step_by(3) {
                for dx in (-r..=r).step_by(3) {
                    let (x, y) = (cx + dx, cy + dy);
                    let (ux, uy) = (x as u32, y as u32);
                    if map.valid_tiles.get(ux, uy) == 0 || map.tiles.get(ux, uy) & 0x7fff == 0 {
                        dry_land = false;
                        break;
                    }
                }
                if !dry_land {
                    break;
                }
            }
            if !dry_land {
                continue;
            }
            let clear = map.players.iter().all(|p| {
                let (dx, dy) = (p.position.x - cx as f32, p.position.y - cy as f32);
                p.is_neutral || (dx * dx + dy * dy).sqrt() >= r as f32 + 8.0
            });
            if !clear {
                continue;
            }
            let apart = placed.iter().all(|&(px, py, pr)| {
                let (dx, dy) = (px - cx as f32, py - cy as f32);
                (dx * dx + dy * dy).sqrt() >= pr + r as f32 + 4.0
            });
            if !apart {
                continue;
            }
            at = Some((cx, cy, r));
            break;
        }
        let Some((cx, cy, r)) = at else { continue };
        let rf = r as f32;
        for dy in -r..=r {
            for dx in -r..=r {
                let d = ((dx * dx + dy * dy) as f32).sqrt() / rf;
                if d > 1.0 {
                    continue;
                }
                let (x, y) = (cx + dx, cy + dy);
                let (ux, uy) = (x as u32, y as u32);
                if map.valid_tiles.get(ux, uy) == 0 || map.flat_tiles.get(ux, uy) != 0 {
                    continue;
                }
                let w = 1.0 - ((d - 0.7) / 0.3).clamp(0.0, 1.0);
                // 2x2 pools by a coarse hash: shallow water among the marsh
                let p = aoi_hash((x / 2) as i32, (y / 2) as i32, map.s.seed ^ 0xA01F_5AA4) > 0.62 && d < 0.85;
                let target = if p { pool } else { marsh };
                let h = map.heights.get(ux, uy);
                map.heights.set(ux, uy, h + (target - h) * w);
                if p && w > 0.5 {
                    map.tiles.set(ux, uy, 0);
                    for tx in (x - 1)..=x {
                        for ty in (y - 1)..=y {
                            if tx < 0 || ty < 0 || tx > extent || ty > extent {
                                continue;
                            }
                            if map.valid_tiles.get(tx as u32, ty as u32) == 0 {
                                continue;
                            }
                            map.tiles.set(tx as u32, ty as u32, 0);
                        }
                    }
                }
            }
        }
        placed.push((cx as f32, cy as f32, rf));
        made += 1;
    }
    made as usize
}

/// "Age of AI": fjords (upstream `mg_fjords`): a deep inlet cut inland from a shore, meandering and narrowing to its
/// head, never through a start. Carved after the lakes and oases and before the high ground, so the plateaus and the
/// hills only meet its banks.
pub fn aoi_fjords(map: &mut Map) -> usize {
    if map.s.is_space_map != 0 {
        return 0;
    }
    let opts = map.aoi_opts;
    let (_rivers, _lakes, _oases, fjords) = aoi_lake_opts(opts);
    if fjords <= 0 || aoi_layout(opts) == 4 {
        return 0;
    }
    let extent = map.s.maximum_x as i32;
    if extent < 32 {
        return 0;
    }
    let range = (map.s.max_int_elevation.wrapping_sub(map.s.min_int_elevation)) as f32;
    if range <= 0.0 {
        return 0;
    }
    let sea = -(map.s.min_int_elevation as f32 / range);
    let deep = sea - 1.0 / range;
    let count = 1 + fjords * 2;
    let mut mouths: Vec<(i32, i32)> = Vec::new();
    let mut made = 0;
    let mut attempt = 0;
    while made < count && attempt < 400 * (count + 1) {
        attempt += 1;
        let hx = aoi_hash(attempt, 0, map.s.seed ^ 0xA01F_F107);
        let hy = aoi_hash(0, attempt, map.s.seed ^ 0xA01F_F108);
        let sx = (extent as f32 * (0.10 + 0.80 * hx)) as i32;
        let sy = (extent as f32 * (0.10 + 0.80 * hy)) as i32;
        if sx < 4 || sy < 4 || sx >= extent - 4 || sy >= extent - 4 {
            continue;
        }
        if map.tiles.get(sx as u32, sy as u32) & 0x7fff == 0 {
            continue;
        }
        // the shore: a water side; the way in is the other one
        let mut dir: Option<(f32, f32)> = None;
        for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (sx + dx, sy + dy);
            if nx < 0 || ny < 0 || nx > extent || ny > extent {
                continue;
            }
            if map.tiles.get(nx as u32, ny as u32) & 0x7fff == 0 {
                dir = Some((-(dx as f32), -(dy as f32)));
                break;
            }
        }
        let Some((mut dx, mut dy)) = dir else { continue };
        if mouths.iter().any(|&(mx, my)| (mx - sx).abs() + (my - sy).abs() < 20) {
            continue;
        }
        let near_start = map.players.iter().any(|p| {
            let (px, py) = (p.position.x - sx as f32, p.position.y - sy as f32);
            !p.is_neutral && (px * px + py * py).sqrt() < 18.0
        });
        if near_start {
            continue;
        }
        let len = 14 + (aoi_hash(attempt, 90, map.s.seed ^ 0xA01F_F109) * 18.0) as i32;
        let (mut x, mut y) = (sx as f32, sy as f32);
        for step in 0..len {
            if step % 4 == 0 {
                let turn = (aoi_hash(attempt, step, map.s.seed ^ 0xA01F_F10A) - 0.5) * 1.2;
                let (c, s) = (um_cos(turn), um_sin(turn));
                let (nx, ny) = (dx * c - dy * s, dx * s + dy * c);
                dx = nx;
                dy = ny;
            }
            x += dx;
            y += dy;
            let (ix, iy) = (x.round() as i32, y.round() as i32);
            if ix < 2 || iy < 2 || ix >= extent - 1 || iy >= extent - 1 {
                break;
            }
            if map.tiles.get(ix as u32, iy as u32) & 0x7fff == 0 {
                break;
            }
            if map.flat_tiles.get(ix as u32, iy as u32) != 0 {
                break;
            }
            let hw = 3.4 - 1.8 * (step as f32 / len as f32);
            let r = hw.ceil() as i32 + 1;
            for oy in -r..=r {
                for ox in -r..=r {
                    let d = ((ox * ox + oy * oy) as f32).sqrt();
                    if d > hw {
                        continue;
                    }
                    let (tx, ty) = (ix + ox, iy + oy);
                    if tx < 0 || ty < 0 || tx > extent || ty > extent {
                        continue;
                    }
                    let (ux, uy) = (tx as u32, ty as u32);
                    if map.valid_tiles.get(ux, uy) == 0 || map.flat_tiles.get(ux, uy) != 0 {
                        continue;
                    }
                    map.heights.set(ux, uy, deep);
                    if d <= hw {
                        map.tiles.set(ux, uy, 0);
                    }
                }
            }
        }
        // the tail: a dry gully notched on up the slope, one corner wide, so the inlet does not end round in the water
        let tail = 10 + (aoi_hash(attempt, 200, map.s.seed ^ 0xA01F_F10B) * 8.0) as i32;
        let gully = sea + 0.05 / range;
        for step in 0..tail {
            if step % 3 == 0 {
                let turn = (aoi_hash(attempt, 300 + step, map.s.seed ^ 0xA01F_F10C) - 0.5) * 0.9;
                let (c, s) = (um_cos(turn), um_sin(turn));
                let (nx, ny) = (dx * c - dy * s, dx * s + dy * c);
                dx = nx;
                dy = ny;
            }
            x += dx;
            y += dy;
            let (ix, iy) = (x.round() as i32, y.round() as i32);
            if ix < 1 || iy < 1 || ix >= extent - 1 || iy >= extent - 1 {
                break;
            }
            let (ux, uy) = (ix as u32, iy as u32);
            if map.valid_tiles.get(ux, uy) == 0 || map.flat_tiles.get(ux, uy) != 0 {
                break;
            }
            let h = map.heights.get(ux, uy);
            if h > gully {
                map.heights.set(ux, uy, gully);
            }
        }
        mouths.push((sx, sy));
        made += 1;
    }
    made as usize
}

/// "Age of AI": erosion (upstream `mg_erosion`): from starts on a grid over the high ground, the steepest way down
/// the flank, dug as a gully one corner wide - deeper at the top, fading at the foot, never under the water. The
/// gullies break a range's even slope into the spurs between them.
pub fn aoi_erosion(map: &mut Map) -> usize {
    let opts = map.aoi_opts;
    let erosion = aoi_erosion_opt(opts);
    if erosion <= 0 || aoi_layout(opts) == 4 {
        return 0;
    }
    let extent = map.s.maximum_x as i32;
    if extent < 32 {
        return 0;
    }
    let sea = map.s.land_elevation_threshold;
    let cell = 5.0 / (erosion as f32).sqrt();
    let cells = (extent as f32 / cell) as i32 + 1;
    let high = sea + 0.05 * (1.0 - sea).max(0.05);
    let mut made = 0;
    for cy in 0..cells {
        for cx in 0..cells {
            let hx = (cx as f32 + aoi_hash(cx, cy, map.s.seed ^ 0xA01F_E0A1)) * cell;
            let hy = (cy as f32 + aoi_hash(cx, cy, map.s.seed ^ 0xA01F_E0A2)) * cell;
            let (sx, sy) = (hx as i32, hy as i32);
            if sx < 2 || sy < 2 || sx >= extent - 1 || sy >= extent - 1 {
                continue;
            }
            let (ux, uy) = (sx as u32, sy as u32);
            if map.valid_tiles.get(ux, uy) == 0 || map.tiles.get(ux, uy) & 0x7fff == 0 {
                continue;
            }
            if map.flat_tiles.get(ux, uy) != 0 {
                continue;
            }
            let h0 = map.heights.get(ux, uy);
            if h0 < high {
                continue;
            }
            // the steepest way down, corner by corner, to the foot or the water
            let (mut x, mut y) = (sx, sy);
            let mut path: Vec<(i32, i32)> = Vec::new();
            let mut steps = 0;
            while steps < 64 {
                steps += 1;
                let mut best = map.heights.get(x as u32, y as u32);
                let (mut bx, mut by) = (x, y);
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 1 || ny < 1 || nx >= extent - 1 || ny >= extent - 1 {
                            continue;
                        }
                        if map.valid_tiles.get(nx as u32, ny as u32) == 0 {
                            continue;
                        }
                        let h = map.heights.get(nx as u32, ny as u32);
                        if h < best {
                            best = h;
                            bx = nx;
                            by = ny;
                        }
                    }
                }
                if bx == x && by == y {
                    break;
                }
                if best < sea {
                    break;
                }
                x = bx;
                y = by;
                path.push((x, y));
            }
            if path.len() < 3 {
                continue;
            }
            let len = path.len() as f32;
            let depth = 0.15 * (h0 - sea);
            let floor = sea + 0.02;
            for (i, &(px, py)) in path.iter().enumerate() {
                let (ux, uy) = (px as u32, py as u32);
                if map.flat_tiles.get(ux, uy) != 0 {
                    break;
                }
                let h = map.heights.get(ux, uy);
                let bed = (h - depth * (1.0 - i as f32 / len)).max(floor);
                if bed < h {
                    map.heights.set(ux, uy, bed);
                }
            }
            made += 1;
        }
    }
    made as usize
}

/// "Age of AI": the planets' seas (upstream `mg_planet_sea`): a wide band across each planet body, its line through
/// the middle, lowered under the water and left owned (a free tile on a space map is space, not sea). The starts' flat
/// discs are kept dry, so the band has a land bridge at every start. The engine clamps a space map's heights to 0 in
/// `apply_heights`; AoI space maps are exempt, so the band is a real sea (water color, water tiles).
pub fn aoi_planet_seas(map: &mut Map) -> usize {
    let opts = map.aoi_opts;
    let layout = aoi_layout(opts);
    if map.s.is_space_map == 0 || layout < 7 {
        return 0;
    }
    let extent = map.s.maximum_x as i32;
    if extent < 32 {
        return 0;
    }
    let range = (map.s.max_int_elevation.wrapping_sub(map.s.min_int_elevation)) as f32;
    if range <= 0.0 {
        return 0;
    }
    let sea = -(map.s.min_int_elevation as f32 / range);
    let deep = sea - 1.0 / range;
    let e = extent as f32;
    let (mut west, mut east, mut all) = (Vec::new(), Vec::new(), Vec::new());
    for p in &map.players {
        if p.is_neutral {
            continue;
        }
        all.push(p.position);
        if p.position.x < e * 0.5 {
            west.push(p.position);
        } else {
            east.push(p.position);
        }
    }
    let mut planets = Vec::new();
    if layout == 7 {
        if west.is_empty() || east.is_empty() {
            planets.push(aoi_planet_blob(&all, e));
        } else {
            planets.push(aoi_planet_blob(&west, e));
            planets.push(aoi_planet_blob(&east, e));
        }
    } else {
        planets.push(aoi_planet_blob(&all, e));
    }
    let mut seas = 0;
    for b in planets {
        let wide = 0.32 * b.rx;
        let x0 = ((b.cx - b.rx) as i32).max(1);
        let x1 = ((b.cx + b.rx) as i32).min(extent - 1);
        let y0 = ((b.cy - b.rx) as i32).max(1);
        let y1 = ((b.cy + b.rx) as i32).min(extent - 1);
        for x in x0..=x1 {
            for y in y0..=y1 {
                let dx = x as f32 - b.cx;
                let dy = y as f32 - b.cy;
                if dx * dx + dy * dy > b.rx * b.rx {
                    continue;
                }
                // the band's half width across its line (slope 1 through the middle)
                if (dx - dy).abs() * 0.70710678 > wide {
                    continue;
                }
                let (ux, uy) = (x as u32, y as u32);
                if map.valid_tiles.get(ux, uy) == 0 || map.tiles.get(ux, uy) & 0x7fff == 0 {
                    continue;
                }
                if map.flat_tiles.get(ux, uy) != 0 {
                    continue;
                }
                map.heights.set(ux, uy, deep);
            }
        }
        seas += 1;
    }
    #[cfg(not(test))]
    if seas > 0 {
        crate::rmap::object::debug_out(&format!("Age of AI planet seas: {} bodies\n", seas));
    }
    seas
}

/// "Age of AI": the hill lands (upstream `mg_hill_lands`): small rises over the player's land, on top of the
/// plateaus and away from the start disc. The amount is the land slot's upper digit (`land + 5 * hills`).
pub fn aoi_hills(map: &mut Map) {
    let opts = map.aoi_opts;
    let hills = aoi_hills_opt(opts);
    if hills <= 0 || aoi_layout(opts) == 4 {
        return;
    }
    let extent = map.s.maximum_x as i32;
    if extent < 32 {
        return;
    }
    let sea = map.s.land_elevation_threshold;
    let high = sea + 0.05 * (1.0 - sea).max(0.05);
    let bumps = hills * 2;
    for (pi, p) in map.players.iter().enumerate() {
        if p.is_neutral || p.tiles.is_empty() {
            continue;
        }
        for b in 0..bumps {
            let ang = aoi_hash(pi as i32, 200 + b, map.s.seed ^ 0xA01F_71B5) * 6.2831853;
            let (ax, ay) = (um_cos(ang), um_sin(ang));
            let off = p.radius.max(6.0) * (0.45 + 0.35 * aoi_hash(pi as i32, 300 + b, map.s.seed));
            let (px, py) = (p.position.x + ax * off, p.position.y + ay * off);
            let r = (p.radius * 0.10).clamp(1.5, 4.0);
            let x0 = ((px - r) as i32).max(0);
            let x1 = ((px + r) as i32).min(extent);
            let y0 = ((py - r) as i32).max(0);
            let y1 = ((py + r) as i32).min(extent);
            for x in x0..=x1 {
                for y in y0..=y1 {
                    let (ux, uy) = (x as u32, y as u32);
                    if map.valid_tiles.get(ux, uy) == 0 || map.flat_tiles.get(ux, uy) != 0 {
                        continue;
                    }
                    if map.tiles.get(ux, uy) & 0x7fff == 0 {
                        continue;
                    }
                    let dx = x as f32 - px;
                    let dy = y as f32 - py;
                    let d = (dx * dx + dy * dy).sqrt() / r;
                    if d > 1.0 {
                        continue;
                    }
                    let t = (1.0 - d).clamp(0.0, 1.0);
                    let t = t * t * (3.0 - 2.0 * t);
                    let h = map.heights.get(ux, uy);
                    if high > h {
                        map.heights.set(ux, uy, h + (high - h) * t);
                    }
                }
            }
        }
    }
}

/// "Age of AI": a plateau on each player's land, away from the start: a raised disc whose edge falls off
/// smoothly (upstream `mg_heights`' plateau fade), so a continent has high ground and cliffs. Only the
/// continent layouts get one (the islands are too small), and it never rises over the start's flat disc.
pub fn aoi_highlands(map: &mut Map) {
    let opts = map.aoi_opts;
    if aoi_layout(opts) == 4 {
        return;
    }
    let extent = map.s.maximum_x as i32;
    if extent < 32 {
        return;
    }
    let sea = map.s.land_elevation_threshold;
    // a raise of a tenth of the way to the top of the height range
    let high = sea + 0.10 * (1.0 - sea).max(0.05);
    for (pi, p) in map.players.iter().enumerate() {
        if p.is_neutral || p.tiles.is_empty() {
            continue;
        }
        let (cx, cy) = (p.position.x, p.position.y);
        let radius = p.radius.max(6.0);
        let plate_r = (radius * 0.30).max(2.0);
        let fall = (plate_r * 0.6).max(1.0);
        let off = radius * 0.75;
        // keep the whole plateau clear of the start's flat disc
        if off - plate_r - fall < 7.0 {
            continue;
        }
        let ang = aoi_hash(pi as i32, 60, map.s.seed ^ 0xA01F_00C1) * 6.2831853;
        let (ax, ay) = (um_cos(ang), um_sin(ang));
        let (px, py) = (cx + ax * off, cy + ay * off);
        // a long ridge rather than a disc: upstream's ranges (a crest line with flanks)
        let r_along = plate_r * 1.8;
        let r_across = plate_r * 0.7;
        let reach = r_along.max(r_across) + fall;
        let x0 = ((px - reach) as i32).max(0);
        let x1 = ((px + reach) as i32).min(extent);
        let y0 = ((py - reach) as i32).max(0);
        let y1 = ((py + reach) as i32).min(extent);
        let band = 0.5f32; // the falloff, in normalized ellipse distance
        for x in x0..=x1 {
            for y in y0..=y1 {
                let (ux, uy) = (x as u32, y as u32);
                if map.valid_tiles.get(ux, uy) == 0 || map.flat_tiles.get(ux, uy) != 0 {
                    continue;
                }
                // only raise land, never the sea
                if map.tiles.get(ux, uy) & 0x7fff == 0 {
                    continue;
                }
                let dx = x as f32 - px;
                let dy = y as f32 - py;
                let du = dx * ax + dy * ay;
                let dv = -dx * ay + dy * ax;
                let (eu, ev) = (du / r_along, dv / r_across);
                let d = (eu * eu + ev * ev).sqrt();
                let t = ((1.0 + band - d) / band).clamp(0.0, 1.0);
                let t = t * t * (3.0 - 2.0 * t);
                let h = map.heights.get(ux, uy);
                if high > h {
                    map.heights.set(ux, uy, h + (high - h) * t);
                }
            }
        }
    }
}

/// `CMUCreateTrees`: each owner's forests, a centre on a ring around one of its clump centres, then a forest grower.
pub fn create_trees(map: &mut Map) {
    if map.tree_types.is_empty() || map.s.max_clumps_per_forest.wrapping_mul(map.s.forests_per_player) == 0 {
        return;
    }
    let water_share = map.s.outer_neutral_percent_land;
    let land_share = map.s.inner_neutral_percent_land;
    let rest = 1.0f32 - map.s.outer_neutral_percent_land - map.s.inner_neutral_percent_land;
    let tiles = lrintf(map.s.tile_count as f32 * map.s.percent_land) as u32;
    let tile_count = tiles as f32;
    let player_trees = lrintf(rest * tile_count * map.s.player_tree_percentage / player_divisor(map) as f32) as u32;
    let land_trees =
        lrintf(land_share * tile_count * map.s.inner_neutral_tree_percentage / map.s.num_inner_neutrals as f32) as u32;
    let water_trees =
        lrintf(water_share * tile_count * map.s.outer_neutral_tree_percentage / map.s.num_outer_neutrals as f32) as u32;
    let spread = map.s.forest_chaos_level;
    for i in 0..map.players.len() {
        let clump_count = map.s.max_clumps_per_forest;
        let per_clump = map.s.forests_per_player;
        let total = if map.players[i].is_neutral {
            if map.players[i].is_moon {
                continue;
            }
            if map.players[i].is_outer {
                water_trees
            } else {
                land_trees
            }
        } else {
            player_trees
        };
        let mut size = total / per_clump.wrapping_mul(clump_count);
        if size == 0 {
            size = 1;
        }
        let distance = lrintf(sqrt_u32(size)) as u32;
        let points = map.players[i].clump_centers.len() as u32;
        if points == 0 {
            continue;
        }
        let step = if points > per_clump {
            points / per_clump + 1
        } else if points < per_clump {
            per_clump / points + 1
        } else {
            1
        };
        let mut index = 0u32;
        for _ in 0..per_clump {
            let distances = vec![distance; clump_count as usize];
            let owner = map.players[i].index as i32;
            let mut clumps = Clumps::new_tree(map, spread, clump_count, size, distances, owner);
            let ring = Ring {
                min_radius: map.s.forest_free_radius,
                max_radius: map.s.forest_free_radius + map.s.forest_free_radius,
                center: map.players[i].clump_centers[index as usize],
            };
            let next = step.wrapping_add(index) % points;
            let mut center = None;
            let mut angle = map.random.generate() * TWO_PI;
            let mut n = 0;
            while n < map.s.max_tree_loop_count && center.is_none() {
                let point = place_point_on_ring(&mut map.random, &ring, &mut angle);
                let x = lrintf(point.x) as u32;
                let y = lrintf(point.y) as u32;
                if is_cell_set(&map.valid_tiles, x, y) && can_place_resource(map, OBJECT_TREE, x, y) {
                    center = Some(Point::new(x as f32, y as f32));
                }
                n += 1;
            }
            if let Some(center) = center {
                clumps.begin(map, center);
                clumps.generate(map);
            }
            index = next;
        }
    }
}

/// `CMUGenerateNeutralPositions`: the outer neutrals, inner neutrals and moons, at spread-out points on their rings.
pub fn generate_neutral_positions(map: &mut Map) {
    let mut occupied: Vec<Point> = map.players.iter().map(|p| p.position).collect();
    let outer = map.s.num_outer_neutrals;
    if outer != 0 {
        let ring = map.s.ring;
        let mut positions = vec![Point::default(); outer as usize];
        place_points_on_ring(&mut map.random, &ring, &mut positions);
        if positions.len() > 1 {
            let spacing = spread_points(
                &mut positions,
                &occupied,
                &ring,
                NEUTRAL_SCALE,
                map.s.convergent_sample_size,
                map.s.convergent_threshold,
                map.s.max_loop_count,
            );
            relax_points(&mut positions, &occupied, &ring, NEUTRAL_SCALE, spacing, map.s.max_loop_count);
        }
        for (i, position) in positions.iter().enumerate() {
            map.players.push(Player {
                index: i as u32,
                is_neutral: true,
                is_outer: true,
                team: TEAM_OUTER_NEUTRAL,
                position: *position,
                ..Player::default()
            });
            occupied.push(*position);
        }
    }
    let inner = map.s.num_inner_neutrals;
    if inner != 0 {
        let ring = map.s.neutral_ring;
        let mut positions = vec![Point::default(); inner as usize];
        place_points_on_ring(&mut map.random, &ring, &mut positions);
        if positions.len() > 1 {
            let spacing = spread_points(
                &mut positions,
                &[],
                &ring,
                NEUTRAL_SCALE,
                map.s.convergent_sample_size,
                map.s.convergent_threshold,
                map.s.max_loop_count,
            );
            relax_points(&mut positions, &[], &ring, NEUTRAL_SCALE, spacing, map.s.max_loop_count);
        }
        for (i, position) in positions.iter().enumerate() {
            map.players.push(Player {
                index: (i as u32).wrapping_add(outer),
                is_neutral: true,
                team: TEAM_INNER_NEUTRAL,
                position: *position,
                ..Player::default()
            });
        }
    }
    let moons = map.s.num_moons;
    if moons != 0 {
        let ring = map.s.moon_ring;
        let mut positions = vec![Point::default(); moons as usize];
        place_points_on_ring(&mut map.random, &ring, &mut positions);
        if positions.len() > 1 {
            let spacing = spread_points(
                &mut positions,
                &[],
                &ring,
                NEUTRAL_SCALE,
                map.s.convergent_sample_size,
                map.s.convergent_threshold,
                map.s.max_loop_count,
            );
            relax_points(&mut positions, &[], &ring, NEUTRAL_SCALE, spacing, map.s.max_loop_count);
        }
        for (i, position) in positions.iter().enumerate() {
            map.players.push(Player {
                index: inner.wrapping_add(outer).wrapping_add(i as u32),
                is_neutral: true,
                is_outer: true,
                is_moon: true,
                team: TEAM_MOON,
                position: *position,
                ..Player::default()
            });
        }
    }
    adjust_positions(map);
}

/// `CMUGeneratePlayerPositions`: every team player as a map owner, start points on the player ring, assigned to
/// teams, team-mates pulled together, positions pushed to valid ground.
pub fn generate_player_positions(map: &mut Map) {
    let count: u32 = map.teams.iter().map(|t| t.players.len() as u32).sum();
    map.s.num_team_players = count;
    for i in 0..count {
        map.players.push(Player { is_outer: true, index: i + 1, ..Player::default() });
    }
    let ring = map.s.ring;
    let mut positions = vec![Point::default(); count as usize];
    place_points_on_ring(&mut map.random, &ring, &mut positions);
    let spacing = spread_points(
        &mut positions,
        &[],
        &ring,
        NEUTRAL_SCALE,
        map.s.convergent_sample_size,
        map.s.convergent_threshold,
        map.s.max_loop_count,
    );
    relax_points(&mut positions, &[], &ring, NEUTRAL_SCALE, spacing, map.s.max_loop_count);
    assign_team_positions(map, &positions);
    spread_teams(&mut map.teams, &ring, map.s.max_angle_between_team_members);
    for t in 0..map.teams.len() {
        for j in 0..map.teams[t].players.len() {
            let number = map.teams[t].players[j];
            map.players[(number - 1) as usize].position = map.teams[t].positions[j];
        }
    }
    adjust_positions(map);
}

/// `CMUAssignTeamPositions`: groups the start points into neighbouring runs, one per team, trying every start point
/// and keeping the most compact grouping.
fn assign_team_positions(map: &mut Map, positions: &[Point]) {
    let team_count = map.teams.len();
    let mut team_positions: Vec<Vec<Point>> = vec![Vec::new(); team_count];
    let mut free = vec![true; team_count];
    let mut best = f32::MAX;
    let mut best_index = 0;
    for (k, position) in positions.iter().enumerate() {
        let mut point = Point::new(position.x + 0.01, position.y);
        let mut remaining: Vec<Point> = positions.to_vec();
        let mut total = 0.0f32;
        for team in &map.teams {
            for _ in 0..team.players.len() {
                let (distance, closest) = find_closest_point(&remaining, point);
                let closest = closest.expect("a point remains for every player");
                total += distance;
                point = remaining[closest];
                remaining.remove(closest);
            }
            if !remaining.is_empty() {
                total -= find_closest_point(&remaining, point).0;
            }
        }
        if total < best {
            best = total;
            best_index = k;
        }
    }
    let mut point = Point::new(positions[best_index].x + 0.01, positions[best_index].y);
    let mut remaining: Vec<Point> = positions.to_vec();
    for (i, team) in map.teams.iter().enumerate() {
        for _ in 0..team.players.len() {
            let (_, closest) = find_closest_point(&remaining, point);
            let closest = closest.expect("a point remains for every player");
            point = remaining[closest];
            team_positions[i].push(point);
            remaining.remove(closest);
        }
    }
    for run in &team_positions {
        let Some(k) = (0..team_count).find(|&k| free[k] && map.teams[k].players.len() == run.len()) else { continue };
        free[k] = false;
        for (j, position) in run.iter().enumerate() {
            map.teams[k].positions[j] = *position;
        }
    }
    for i in 0..team_count {
        for j in 0..map.teams[i].players.len() {
            let number = map.teams[i].players[j];
            map.players[(number - 1) as usize].team = i as i32;
        }
    }
}

/// `CMUWrapAngle`.
fn wrap_angle(mut angle: f32) -> f32 {
    while angle > 3.1415927 {
        angle -= 6.2831855;
    }
    while angle < -3.1415927 {
        angle += 6.2831855;
    }
    angle
}

#[derive(Clone, Copy, Default)]
struct TeamAngle {
    distance: f32,
    angle: f32,
    index: u32,
}

/// `CMUSpreadTeams`: pulls each team's members together around the ring centre.
fn spread_teams(teams: &mut [Team], ring: &Ring, spread: f32) {
    let mut base_angle = 0.0f32;
    for team in teams.iter_mut() {
        let count = team.players.len() as u32;
        if count <= 1 {
            continue;
        }
        let mut angles = vec![TeamAngle::default(); count as usize];
        let mut offset = Vector::default();
        for i in 0..count as usize {
            angles[i].index = i as u32;
            let point = team.positions[i];
            offset.x = point.x - ring.center.x;
            offset.y = point.y - ring.center.y;
            angles[i].distance = offset.magnitude();
            angles[i].angle = um_arctan2(-offset.x, offset.y);
            if i == 0 {
                base_angle = angles[0].angle;
                angles[0].angle = 0.0;
            } else {
                let delta = wrap_angle(angles[i].angle - base_angle) / (i as u32 + 1) as f32;
                base_angle = wrap_angle(delta + base_angle);
                angles[i].angle = wrap_angle(angles[i].angle - base_angle);
                for entry in angles.iter_mut().take(i) {
                    entry.angle = wrap_angle(entry.angle - delta);
                }
            }
        }
        for i in 0..count as usize - 1 {
            for j in i + 1..count as usize {
                if angles[j].angle < angles[i].angle {
                    angles.swap(i, j);
                }
            }
        }
        let mut low = (count >> 1).wrapping_sub(1);
        let mut high = (count >> 1).wrapping_add(1);
        while low < count || high < count {
            if low < count && angles[(low + 1) as usize].angle - angles[low as usize].angle > spread {
                angles[low as usize].angle = angles[(low + 1) as usize].angle - spread;
            }
            if high < count && angles[high as usize].angle - angles[(high - 1) as usize].angle > spread {
                angles[high as usize].angle = spread + angles[(high - 1) as usize].angle;
            }
            low = low.wrapping_sub(1);
            high = high.wrapping_add(1);
        }
        for entry in &angles {
            let rotation = Rotation::yaw(base_angle + entry.angle);
            let rotated = rotation.apply(Vector { x: 0.0, y: entry.distance, z: 0.0 });
            team.positions[entry.index as usize] = Point::new(ring.center.x + rotated.x, ring.center.y + rotated.y);
        }
    }
}

/// `CMUAdjustPositions`: moves every unplaced owner along the line from the map centre until a valid spot with a
/// usable square around it.
fn adjust_positions(map: &mut Map) {
    let mut border = (map.s.minimum_start_position_to_map_edge.wrapping_add(map.s.water_border)) as u32;
    if map.s.map_characteristics & CHARACTERISTIC_EARTH_OR_MARS != 0 {
        border = border.wrapping_sub(map.s.water_border as u32);
    }
    let center = Point::new(map.s.maximum_x as f32 * 0.5, map.s.maximum_y as f32 * 0.5);
    let area = map.s.flat_area;
    let abs = |v: f32| if v < 0.0 { -v } else { v };
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    let size = if abs(width) > abs(height) { lrintf(abs(width)) as u32 } else { lrintf(abs(height)) as u32 };
    for i in 0..map.players.len() {
        if map.players[i].is_placed {
            continue;
        }
        let position = map.players[i].position;
        let mut direction = Vector { x: position.x - center.x, y: position.y - center.y, z: 0.0 };
        direction.normalize();
        let mut step = if map.players[i].is_moon {
            1.0f32
        } else if map.players[i].is_outer {
            map.s.outer_push_from_map_center as f32
        } else {
            map.s.inner_push_from_map_center as f32
        };
        let radius = if !map.players[i].is_neutral {
            size.wrapping_add(border)
        } else if map.players[i].is_moon {
            0
        } else {
            border
        };
        let mut searching = true;
        let mut j = 0;
        while j < map.s.max_loop_count && searching {
            let offset = direction.scale(step);
            let x = lrintf(offset.x + position.x) as u32;
            let y = lrintf(position.y + offset.y) as u32;
            if x < map.s.grid_size
                && y < map.s.grid_size
                && map.valid_tiles.get(x, y) != 0
                && !is_square_open(&map.valid_tiles, x, y, radius)
            {
                searching = false;
                map.players[i].position = Point::new(x as f32, y as f32);
            } else {
                step -= 1.0;
            }
            j += 1;
        }
        map.players[i].is_placed = true;
    }
}

/// `CMUGenerateResources`.
pub fn generate_resources(map: &mut Map) {
    let mut sites: Vec<Vec<Point>> = map.players.iter().map(|p| vec![p.position]).collect();
    place_player_objects(map);
    for kind in 0..OBJECT_COUNT {
        place_objects(map, &mut sites, kind);
    }
    place_spaced_objects(map, &mut sites);
    place_resources(map, &mut sites);
}

#[derive(Clone, Copy)]
struct Segment {
    start: Point,
    end: Point,
}

#[derive(Clone, Copy)]
struct Candidate {
    segment: Segment,
    distance: f32,
}

/// `CMUConnectNext`: connects the next remaining point to its nearest connected point, adding up to `count - 1` more
/// of its shortest links.
fn connect_next(remaining: &mut Vec<Point>, connected: &mut Vec<Point>, segments: &mut Vec<Segment>, count: u32) {
    let the_count = connected.len();
    let mut best = 0.0f32;
    let mut best_index = 0;
    for (i, point) in connected.iter().enumerate() {
        let distance = remaining[0].distance_to_squared(*point);
        if distance < best || i == 0 {
            best = distance;
            best_index = i;
        }
    }
    let start = remaining[0];
    let end = connected[best_index];
    segments.push(Segment { start, end });
    if count > 1 {
        let mut candidates = Vec::new();
        for point in remaining.iter().skip(1) {
            candidates.push(Candidate {
                segment: Segment { start, end: *point },
                distance: start.distance_to_squared(*point),
            });
        }
        for (i, point) in connected.iter().enumerate().take(the_count) {
            if i != best_index {
                candidates.push(Candidate {
                    segment: Segment { start, end: *point },
                    distance: start.distance_to_squared(*point),
                });
            }
        }
        for _ in 1..count {
            if candidates.is_empty() {
                continue;
            }
            let mut shortest = 0;
            for (i, candidate) in candidates.iter().enumerate() {
                if candidate.distance < candidates[shortest].distance {
                    shortest = i;
                }
            }
            segments.push(candidates[shortest].segment);
            candidates.remove(shortest);
        }
    }
    connected.push(remaining[0]);
    remaining.remove(0);
}

/// `CMUDrawShallows`: raises the heights along each segment, at the shallows width, up to the shallows elevation.
fn draw_shallows(map: &mut Map, segments: &[Segment]) {
    let half_width = map.s.shallows_width as f32 * 0.5;
    let size = map.heights.size;
    let elevation = map.s.shallows_elevation;
    let mut line = Vec::new();
    let mut width = Vec::new();
    for segment in segments {
        let rotation = Rotation::yaw(HALF_PI);
        let direction = Vector { x: segment.end.x - segment.start.x, y: segment.end.y - segment.start.y, z: 0.0 };
        let mut normal = rotation.apply(direction);
        normal.normalize();
        normal.x *= half_width;
        normal.y *= half_width;
        segment.start.interpolate_to(segment.end, 1.0, &mut line);
        for point in &line {
            let left = Point::new(point.x + normal.x, point.y + normal.y);
            let right = Point::new(point.x - normal.x, point.y - normal.y);
            left.interpolate_to(right, 1.0, &mut width);
            for w in &width {
                let wx = lrintf(w.x - 1.0) as u32;
                let wy = lrintf(w.y - 1.0) as u32;
                let mut x = wx;
                while x < wx.wrapping_add(3) {
                    let mut y = wy;
                    while y < wy.wrapping_add(3) {
                        if x < size && y < size && map.heights.get(x, y) < elevation {
                            map.heights.set(x, y, elevation);
                        }
                        y = y.wrapping_add(1);
                    }
                    x = x.wrapping_add(1);
                }
            }
        }
    }
}

/// `CMUGenerateShallows`: one random tile per land mass, connected from the first of the farthest pair.
pub fn generate_shallows(map: &mut Map) {
    if map.s.generate_shallows == 0 || map.s.max_shallow_connections_per_player <= 0 {
        return;
    }
    let mut remaining = Vec::new();
    for player in 0..map.players.len() {
        if !map.players[player].tiles.is_empty() {
            let last = map.players[player].tiles.len() as i32 - 1;
            let index = map.random_integers.generate_int(0, last) as usize;
            remaining.push(map.players[player].tiles[index]);
        }
    }
    if remaining.is_empty() {
        return;
    }
    let mut best = 0.0f32;
    let mut best_index = 0;
    for i in 0..remaining.len() - 1 {
        for j in i + 1..remaining.len() {
            let distance = remaining[i].distance_to_squared(remaining[j]);
            if distance > best {
                best = distance;
                best_index = i;
            }
        }
    }
    let mut connected = vec![remaining[best_index]];
    remaining.remove(best_index);
    let mut segments = Vec::new();
    while !remaining.is_empty() {
        connect_next(&mut remaining, &mut connected, &mut segments, map.s.max_shallow_connections_per_player as u32);
    }
    draw_shallows(map, &segments);
}

/// One step of the generator, as the `rmap` PIM entry points call them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    PlayerPositions,
    NeutralPositions,
    PlayerLandWater,
    FlatMap,
    HeightMap,
    FilterHeightMap,
    Shallows,
    AoiRivers,
    AoiLakes,
    AoiOases,
    AoiSwamps,
    AoiFjords,
    AoiHighlands,
    AoiHills,
    AoiErosion,
    AoiPlanetSeas,
    Resources,
    Trees,
}

/// Runs one step on the map.
pub fn run_step(map: &mut Map, step: Step) {
    match step {
        Step::PlayerPositions => generate_player_positions(map),
        Step::NeutralPositions => generate_neutral_positions(map),
        Step::PlayerLandWater => create_land_water_map(map),
        Step::FlatMap => create_flat_map(map),
        Step::HeightMap => fractal::create_height_map(map),
        Step::FilterHeightMap => fractal::filter_height_map(map),
        Step::Shallows => generate_shallows(map),
        Step::AoiRivers => aoi_rivers(map),
        Step::AoiLakes => aoi_lakes(map),
        Step::AoiOases => aoi_oases(map),
        Step::AoiSwamps => {
            aoi_swamps(map);
        }
        Step::AoiFjords => {
            aoi_fjords(map);
        }
        Step::AoiHighlands => aoi_highlands(map),
        Step::AoiHills => aoi_hills(map),
        Step::AoiErosion => {
            aoi_erosion(map);
        }
        Step::AoiPlanetSeas => {
            aoi_planet_seas(map);
        }
        Step::Resources => generate_resources(map),
        Step::Trees => create_trees(map),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rmap::map::{Grid, URandomState};
    use ee_base::random::URandom;

    fn test_map(size: u32) -> Map {
        let n = size + 1;
        let mut map = Map::default();
        map.s.grid_size = size;
        map.s.maximum_x = size;
        map.s.maximum_y = size;
        map.s.max_loop_count = 200;
        map.s.max_iterations_clump_growth = 100;
        map.s.convergent_sample_size = 2.0;
        map.s.convergent_threshold = 0.1;
        map.s.tile_count = n * n;
        map.valid_tiles = Grid::new(n, 1);
        map.claimed_tiles = Grid::new(n, 0);
        map.flat_tiles = Grid::new(n, 0);
        map.tiles = Grid::new(n, 0);
        map.heights = Grid::new(n, 0.5);
        map.random = URandomState(URandom::new(11));
        map.random_integers = URandomState(URandom::new(13));
        let radius = size as f32 * 0.25;
        map.s.ring =
            Ring { center: Point::new(size as f32 * 0.5, size as f32 * 0.5), min_radius: radius, max_radius: radius };
        map
    }

    fn two_players(map: &mut Map) {
        map.teams = vec![
            Team { players: vec![1], positions: vec![Point::default()] },
            Team { players: vec![2], positions: vec![Point::default()] },
        ];
    }

    #[test]
    fn wrap_angle_brings_angles_into_range() {
        assert_eq!(wrap_angle(0.5), 0.5);
        assert!((wrap_angle(7.0) - (7.0 - 6.2831855)).abs() < 1e-5);
        assert!((wrap_angle(-7.0) + (7.0 - 6.2831855)).abs() < 1e-5);
    }

    #[test]
    fn player_positions_add_owners_and_assign_teams() {
        let mut map = test_map(32);
        two_players(&mut map);
        generate_player_positions(&mut map);
        assert_eq!(map.s.num_team_players, 2);
        assert_eq!(map.players.len(), 2);
        assert_eq!(map.players[0].index, 1);
        assert_eq!(map.players[1].index, 2);
        assert!(map.players.iter().all(|p| p.is_placed && !p.is_neutral));
        assert_eq!(map.players[0].team, 0);
        assert_eq!(map.players[1].team, 1);
    }

    #[test]
    fn neutrals_get_their_kinds_and_indices() {
        let mut map = test_map(32);
        map.s.num_outer_neutrals = 1;
        map.s.num_inner_neutrals = 1;
        map.s.num_moons = 1;
        map.s.neutral_ring = map.s.ring;
        map.s.moon_ring = map.s.ring;
        generate_neutral_positions(&mut map);
        assert_eq!(map.players.len(), 3);
        assert_eq!(map.players[0].team, TEAM_OUTER_NEUTRAL);
        assert_eq!((map.players[1].team, map.players[1].index), (TEAM_INNER_NEUTRAL, 1));
        assert_eq!((map.players[2].team, map.players[2].index), (TEAM_MOON, 2));
        assert!(map.players[2].is_moon && map.players[2].is_outer);
    }

    #[test]
    fn land_water_records_tiles_and_radius() {
        let mut map = test_map(32);
        two_players(&mut map);
        generate_player_positions(&mut map);
        map.s.percent_land = 0.2;
        map.s.player_land_clumps = 2;
        map.s.player_land_chaos = 0.5;
        map.s.num_inner_neutrals = 1;
        map.s.num_outer_neutrals = 1;
        create_land_water_map(&mut map);
        for player in &map.players {
            assert_eq!(player.tile_count as usize, player.tiles.len());
            assert!(player.tile_count > 0);
            assert!(player.radius > 0.0);
            assert!(!player.clump_centers.is_empty());
        }
        assert_eq!(map.clump_circles.len(), 2);
    }

    #[test]
    fn shallows_are_skipped_unless_asked_for() {
        let mut map = test_map(16);
        map.players.push(Player { tiles: vec![Point::new(1.0, 1.0)], ..Player::default() });
        map.players.push(Player { tiles: vec![Point::new(12.0, 12.0)], ..Player::default() });
        map.s.shallows_elevation = 0.9;
        map.s.shallows_width = 2;
        let before = map.heights.clone();
        generate_shallows(&mut map);
        assert_eq!(map.heights, before);
        map.s.generate_shallows = 1;
        map.s.max_shallow_connections_per_player = 1;
        generate_shallows(&mut map);
        assert_eq!(map.heights.get(6, 6), 0.9);
    }

    #[test]
    fn connect_next_links_the_nearest_and_extra_short_links() {
        let mut remaining = vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0)];
        let mut connected = vec![Point::new(10.0, 0.0), Point::new(3.0, 0.0)];
        let mut segments = Vec::new();
        connect_next(&mut remaining, &mut connected, &mut segments, 2);
        assert_eq!(segments.len(), 2);
        assert_eq!(segments[0].end, Point::new(3.0, 0.0));
        assert_eq!(segments[1].end, Point::new(1.0, 0.0)); // the shortest other link
        assert_eq!(connected.len(), 3);
        assert_eq!(remaining.len(), 1);
    }

    #[test]
    fn trees_without_tree_types_do_nothing() {
        let mut map = test_map(16);
        map.players.push(Player { clump_centers: vec![Point::new(8.0, 8.0)], ..Player::default() });
        create_trees(&mut map);
        assert!(map.objects.is_empty());
    }

    #[test]
    fn spread_teams_keeps_members_within_the_maximum_angle() {
        let ring = Ring { center: Point::new(0.0, 0.0), min_radius: 10.0, max_radius: 10.0 };
        let mut teams =
            vec![Team { players: vec![1, 2], positions: vec![Point::new(10.0, 0.0), Point::new(-10.0, 0.0)] }];
        spread_teams(&mut teams, &ring, 0.5);
        let a = teams[0].positions[0];
        let b = teams[0].positions[1];
        // the chord of 0.5 radians on a ring of radius 10: 2 r sin(0.25)
        assert!((a.distance_to(b) - 2.0 * 10.0 * 0.247_404).abs() < 0.1, "{a:?} {b:?}");
    }

    #[test]
    fn aoi_land_makes_two_continents_with_dry_starts() {
        let mut map = test_map(64);
        map.aoi = true;
        map.players = vec![
            Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() },
            Player { position: Point::new(50.0, 30.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        for (i, player) in map.players.iter().enumerate() {
            let (x, y) = (player.position.x as u32, player.position.y as u32);
            assert_ne!(map.tiles.get(x, y) & 0x7fff, 0, "player {} starts in the sea", i + 1);
            assert_eq!(player.tile_count as usize, player.tiles.len());
            assert!(player.tile_count > 100, "player {} has {} tiles", i + 1, player.tile_count);
            assert!(!player.clump_centers.is_empty());
            assert!(player.tiles.iter().all(|t| map.tiles.get(t.x as u32, t.y as u32) & 0x7fff != 0));
        }
        // the channel between them is water
        assert_eq!(map.tiles.get(32, 32) & 0x7fff, 0);
    }

    #[test]
    fn aoi_highlands_raise_land_but_not_the_start_disc() {
        let mut map = test_map(64);
        map.aoi = true;
        map.aoi_opts = [1, 0, 1, 1, 0];
        map.s.land_elevation_threshold = 0.5;
        map.players = vec![Player { position: Point::new(32.0, 32.0), index: 1, ..Player::default() }];
        aoi_land(&mut map);
        let before = map.heights.clone();
        aoi_highlands(&mut map);
        let raised = (0..64).any(|x| (0..64).any(|y| map.heights.get(x, y) > before.get(x, y) + 1e-6));
        assert!(raised, "a continent got no high ground");
        // the start's flat disc is untouched
        assert_eq!(map.heights.get(32, 32), before.get(32, 32));
        assert_eq!(map.flat_tiles.get(32, 32), 1);
    }

    #[test]
    fn aoi_layouts_produce_distinct_land_counts() {
        let run = |layout: i32| {
            let mut map = test_map(64);
            map.aoi = true;
            map.aoi_opts = [layout, 0, 1, 1, 0];
            map.players = vec![
                Player { position: Point::new(16.0, 20.0), index: 1, ..Player::default() },
                Player { position: Point::new(48.0, 44.0), index: 2, ..Player::default() },
            ];
            aoi_land(&mut map);
            (0..64)
                .flat_map(|x| (0..64).map(move |y| (x, y)))
                .filter(|&(x, y)| map.tiles.get(x, y) & 0x7fff != 0)
                .count()
        };
        let counts: Vec<usize> = (0..7).map(run).collect();
        // every layout makes some land
        assert!(counts.iter().all(|&c| c > 100), "a layout made almost no land: {counts:?}");
        // the archipelago (its islets) is the least land of the set
        assert_eq!(counts[4], *counts.iter().min().unwrap(), "archipelago is not the least land: {counts:?}");
        // one landmass, the lakes map and the one continent/donut are the most
        assert!(
            counts[5] > counts[4] && counts[6] > counts[4] && counts[1] > counts[4] && counts[3] > counts[4],
            "layout land counts: {counts:?}"
        );
        // a single landmass leaves almost no channel: far more land than two continents
        assert!(
            counts[5] > counts[0],
            "one landmass ({}) is not larger than two continents ({})",
            counts[5],
            counts[0]
        );
    }

    #[test]
    fn aoi_more_rivers_carve_more_water() {
        let run = |rivers: i32| {
            let mut map = test_map(64);
            map.aoi = true;
            map.aoi_opts = [0, 0, 1, 1, rivers];
            map.s.min_int_elevation = -10;
            map.s.max_int_elevation = 10;
            map.s.land_elevation_threshold = 0.5;
            map.players = vec![
                Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() },
                Player { position: Point::new(50.0, 32.0), index: 2, ..Player::default() },
            ];
            aoi_land(&mut map);
            aoi_rivers(&mut map);
            let sea = -(map.s.min_int_elevation as f32 / 20.0);
            (0..64).flat_map(|x| (0..64).map(move |y| (x, y))).filter(|&(x, y)| map.heights.get(x, y) < sea).count()
        };
        let one = run(1);
        let two = run(2);
        assert!(one > 0, "rivers=1 carved nothing");
        assert!(two > one, "rivers=2 ({two}) did not carve more than rivers=1 ({one})");
    }

    #[test]
    fn aoi_one_continent_has_no_central_channel() {
        let mut map = test_map(64);
        map.aoi = true;
        map.aoi_opts = [1, 0, 2, 1, 0];
        map.players = vec![
            Player { position: Point::new(20.0, 32.0), index: 1, ..Player::default() },
            Player { position: Point::new(44.0, 32.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        // one continent: the middle column is mostly dry (no north-south channel)
        let dry = (4..60).filter(|&y| map.tiles.get(32, y) & 0x7fff != 0).count();
        assert!(dry > 40, "one-continent map has a channel: only {dry} dry of 56");
    }

    #[test]
    fn aoi_two_continents_are_split_by_a_channel() {
        let mut map = test_map(64);
        map.aoi = true;
        map.aoi_opts = [0, 0, 1, 1, 0];
        map.players = vec![
            Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() },
            Player { position: Point::new(50.0, 32.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        // the middle column is mostly water (the channel)
        let water = (4..60).filter(|&y| map.tiles.get(32, y) & 0x7fff == 0).count();
        assert!(water > 30, "two-continent map has no channel: only {water} water of 56");
    }

    #[test]
    fn aoi_rotation_keeps_starts_dry() {
        for rot in 0..4 {
            let mut map = test_map(64);
            map.aoi = true;
            map.aoi_opts = [0, rot, 1, 1, 0];
            map.players = vec![
                Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() },
                Player { position: Point::new(50.0, 32.0), index: 2, ..Player::default() },
            ];
            aoi_land(&mut map);
            for p in &map.players {
                let (x, y) = (p.position.x as u32, p.position.y as u32);
                assert_ne!(map.tiles.get(x, y) & 0x7fff, 0, "rot {rot}: start in sea");
            }
        }
    }

    #[test]
    fn aoi_rotation_changes_the_land_mask() {
        let base = |rot: i32| {
            let mut map = test_map(64);
            map.aoi = true;
            map.aoi_opts = [0, rot, 1, 1, 0];
            map.players = vec![
                Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() },
                Player { position: Point::new(50.0, 32.0), index: 2, ..Player::default() },
            ];
            aoi_land(&mut map);
            map
        };
        let m0 = base(0);
        let m1 = base(1);
        // rotation must change at least one tile's land/water status
        let mut diff = 0;
        for x in 0..64 {
            for y in 0..64 {
                let a = m0.tiles.get(x, y) & 0x7fff != 0;
                let b = m1.tiles.get(x, y) & 0x7fff != 0;
                if a != b {
                    diff += 1;
                }
            }
        }
        assert!(diff > 100, "rotation 1 changed only {diff} tiles");
    }

    #[test]
    fn aoi_land_option_changes_continent_height() {
        // land_scale (opts[2]) must affect the continent's vertical extent
        let run = |land: i32| {
            let mut map = test_map(64);
            map.aoi = true;
            map.aoi_opts = [0, 0, land, 1, 0];
            map.players = vec![
                Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() },
                Player { position: Point::new(50.0, 32.0), index: 2, ..Player::default() },
            ];
            aoi_land(&mut map);
            map
        };
        let a = run(0);
        let b = run(2);
        // the number of land tiles should differ
        let la: usize = (0..64)
            .flat_map(|x| (0..64).map(move |y| (x, y)))
            .filter(|&(x, y)| a.tiles.get(x, y) & 0x7fff != 0)
            .count();
        let lb: usize = (0..64)
            .flat_map(|x| (0..64).map(move |y| (x, y)))
            .filter(|&(x, y)| b.tiles.get(x, y) & 0x7fff != 0)
            .count();
        assert!(
            (la as i32 - lb as i32).abs() > 50,
            "land option changed land by only {}",
            (la as i32 - lb as i32).abs()
        );
    }

    #[test]
    fn aoi_rivers_option_carves_water() {
        let run = |rivers: i32| {
            let mut map = test_map(64);
            map.aoi = true;
            map.aoi_opts = [0, 0, 1, 1, rivers];
            map.s.min_int_elevation = -10;
            map.s.max_int_elevation = 10;
            map.s.land_elevation_threshold = 0.5;
            map.players = vec![Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() }];
            aoi_land(&mut map);
            aoi_rivers(&mut map);
            map
        };
        let a = run(0);
        let b = run(1);
        // rivers=1 must carve at least one cell below the sea level
        let carved_a = (0..64).any(|x| (0..64).any(|y| a.heights.get(x, y) < 0.5));
        let carved_b = (0..64).any(|x| (0..64).any(|y| b.heights.get(x, y) < 0.5));
        assert!(!carved_a, "rivers=0 carved a river");
        assert!(carved_b, "rivers=1 carved no river");
    }

    #[test]
    fn aoi_rotation_turns_the_channel() {
        // rotation 1 (a quarter turn) moves the vertical channel to a horizontal one
        let mut map = test_map(64);
        map.aoi = true;
        map.aoi_opts = [0, 1, 1, 1, 0];
        map.players = vec![
            Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() },
            Player { position: Point::new(50.0, 30.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        // the centre stays water
        assert_eq!(map.tiles.get(32, 32) & 0x7fff, 0);
        // a horizontal band through the middle is mostly water
        let water: usize = (0..=64).filter(|&x| map.tiles.get(x, 32) & 0x7fff == 0).count();
        assert!(water > 32, "rotation did not open a horizontal channel: {water}");
    }

    #[test]
    fn aoi_archipelago_gives_each_start_its_own_island() {
        let mut map = test_map(64);
        map.aoi = true;
        map.aoi_opts = [4, -1, 1, 1, 1];
        map.players = vec![
            Player { position: Point::new(20.0, 20.0), index: 1, ..Player::default() },
            Player { position: Point::new(44.0, 44.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        for player in &map.players {
            let (x, y) = (player.position.x as u32, player.position.y as u32);
            assert_ne!(map.tiles.get(x, y) & 0x7fff, 0, "a start is in the sea");
            assert!(player.tile_count > 100, "a start has only {} tiles", player.tile_count);
        }
        // the middle between the two islands is deep water
        assert_eq!(map.tiles.get(32, 32) & 0x7fff, 0);
    }

    #[test]
    fn aoi_donut_keeps_the_centre_at_sea() {
        let mut map = test_map(64);
        map.aoi = true;
        map.aoi_opts = [3, -1, 1, 1, 1];
        map.players = vec![
            Player { position: Point::new(20.0, 20.0), index: 1, ..Player::default() },
            Player { position: Point::new(44.0, 20.0), index: 2, ..Player::default() },
            Player { position: Point::new(20.0, 44.0), index: 3, ..Player::default() },
            Player { position: Point::new(44.0, 44.0), index: 4, ..Player::default() },
        ];
        aoi_land(&mut map);
        for player in &map.players {
            let (x, y) = (player.position.x as u32, player.position.y as u32);
            assert_ne!(map.tiles.get(x, y) & 0x7fff, 0, "a start is in the sea");
        }
        assert_eq!(map.tiles.get(32, 32) & 0x7fff, 0, "the donut's centre is not sea");
    }

    #[test]
    fn aoi_rivers_carve_water_and_leave_fords() {
        let mut map = test_map(64);
        map.aoi = true;
        map.s.min_int_elevation = -10;
        map.s.max_int_elevation = 10;
        map.s.land_elevation_threshold = 0.5;
        map.aoi_opts = [0, -1, 1, 1, 1];
        map.players = vec![Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() }];
        map.tiles = Grid::new(65, 1);
        aoi_rivers(&mut map);
        // a water cell in the river and none in the ford rows
        assert!((8..=20).any(|x| map.heights.get(x, 10) < map.s.land_elevation_threshold));
        assert!((0..64).all(|x| map.heights.get(x, 1) >= map.s.land_elevation_threshold));
    }

    #[test]
    fn aoi_land_layout_is_one_landmass_without_a_channel() {
        let mut map = test_map(64);
        map.aoi = true;
        map.aoi_opts = [5, 0, 2, 1, 0];
        map.players = vec![
            Player { position: Point::new(14.0, 32.0), index: 1, ..Player::default() },
            Player { position: Point::new(50.0, 32.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        let dry = (4..60).filter(|&y| map.tiles.get(32, y) & 0x7fff != 0).count();
        assert!(dry > 40, "the land layout has a channel: only {dry} dry of 56");
    }

    #[test]
    fn aoi_oases_carve_water_in_the_hot_lands() {
        let run = |oases: i32| {
            let mut map = test_map(64);
            map.aoi = true;
            map.s.min_int_elevation = -10;
            map.s.max_int_elevation = 10;
            map.s.land_elevation_threshold = 0.5;
            // layout 5 (one landmass), rivers 0, no lakes, `oases`
            map.aoi_opts = [5, 0, 2, 1, oases * 9];
            map.players = vec![Player { position: Point::new(32.0, 48.0), index: 1, ..Player::default() }];
            aoi_land(&mut map);
            aoi_oases(&mut map);
            let sea = -(map.s.min_int_elevation as f32 / 20.0);
            (0..64)
                .flat_map(|x| (0..64).map(move |y| (x, y)))
                .filter(|&(x, y)| map.tiles.get(x, y) & 0x7fff == 0 && map.heights.get(x, y) < sea)
                .count()
        };
        assert_eq!(run(0), 0, "oases=0 carved water");
        assert!(run(2) > 0, "oases=2 carved no oasis");
    }

    #[test]
    fn aoi_erosion_digs_gullies_down_the_high_ground() {
        let run = |erosion: i32, seed: u32| {
            let mut map = test_map(96);
            map.aoi = true;
            map.s.seed = seed;
            map.s.land_elevation_threshold = 0.5;
            // layout 1, hills 0, `erosion`
            map.aoi_opts = [1, 0, 2 + 5 * (3 * erosion), 1, 0];
            map.players = vec![Player { position: Point::new(48.0, 48.0), index: 1, ..Player::default() }];
            aoi_land(&mut map);
            aoi_highlands(&mut map);
            let start = map.heights.get(48, 48);
            let made = aoi_erosion(&mut map);
            // a gully never digs land under the water
            let sea = map.s.land_elevation_threshold;
            let low = (0..96)
                .flat_map(|x| (0..96).map(move |y| (x, y)))
                .filter(|&(x, y)| map.tiles.get(x, y) & 0x7fff != 0 && map.heights.get(x, y) < sea)
                .count();
            (made, map.heights.get(48, 48) != start, low)
        };
        assert_eq!(run(0, 1), (0, false, 0), "erosion=0 changed the ground");
        let mut found = false;
        for seed in 1..=10 {
            let (made, _, low) = run(2, seed);
            assert_eq!(low, 0, "a gully dug under the water");
            found |= made > 0;
        }
        assert!(found, "no seed found high ground to erode");
    }

    #[test]
    fn aoi_planets_make_two_bodies_with_space_between() {
        let mut map = test_map(96);
        map.aoi = true;
        map.s.is_space_map = 1;
        map.aoi_opts = [7, 0, 2, 1, 0];
        map.players = vec![
            Player { position: Point::new(24.0, 48.0), index: 1, ..Player::default() },
            Player { position: Point::new(72.0, 48.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        for p in &map.players {
            let (x, y) = (p.position.x as u32, p.position.y as u32);
            assert_ne!(map.tiles.get(x, y) & 0x7fff, 0, "a start is in space");
            assert!(p.tile_count > 100, "a planet has only {} tiles", p.tile_count);
        }
        // the space between the bodies is not land
        assert_eq!(map.tiles.get(48, 48) & 0x7fff, 0, "no space between the planets");
    }

    #[test]
    fn aoi_planets_have_moons_beside_them() {
        let mut map = test_map(96);
        map.aoi = true;
        map.s.is_space_map = 1;
        map.aoi_opts = [7, 0, 2, 1, 0];
        map.players = vec![
            Player { position: Point::new(24.0, 48.0), index: 1, ..Player::default() },
            Player { position: Point::new(72.0, 48.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        // 4-connected land regions: two planets and two moons
        let mut seen = vec![false; 96 * 97];
        let mut regions = 0;
        for x in 0..96u32 {
            for y in 0..96u32 {
                let i = (x * 97 + y) as usize;
                if seen[i] || map.tiles.get(x, y) & 0x7fff == 0 {
                    continue;
                }
                regions += 1;
                let mut stack = vec![(x, y)];
                seen[i] = true;
                while let Some((cx, cy)) = stack.pop() {
                    for (nx, ny) in [(cx.wrapping_sub(1), cy), (cx + 1, cy), (cx, cy.wrapping_sub(1)), (cx, cy + 1)] {
                        if nx >= 96 || ny >= 96 {
                            continue;
                        }
                        let j = (nx * 97 + ny) as usize;
                        if !seen[j] && map.tiles.get(nx, ny) & 0x7fff != 0 {
                            seen[j] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }
        }
        assert!(regions >= 4, "only {regions} bodies (two planets and two moons expected)");
    }

    #[test]
    fn aoi_planet_seas_carve_a_band_but_keep_the_starts_dry() {
        let mut map = test_map(96);
        map.aoi = true;
        map.s.is_space_map = 1;
        map.s.min_int_elevation = -10;
        map.s.max_int_elevation = 10;
        map.s.land_elevation_threshold = 0.5;
        map.aoi_opts = [7, 0, 2, 1, 0];
        map.players = vec![
            Player { position: Point::new(24.0, 48.0), index: 1, ..Player::default() },
            Player { position: Point::new(72.0, 48.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        let seas = aoi_planet_seas(&mut map);
        assert_eq!(seas, 2, "a planet got no sea");
        let sea = -(map.s.min_int_elevation as f32 / 20.0);
        let water = (0..96)
            .flat_map(|x| (0..96).map(move |y| (x, y)))
            .filter(|&(x, y)| map.tiles.get(x, y) & 0x7fff != 0 && map.heights.get(x, y) < sea)
            .count();
        assert!(water > 0, "the seas carved no water");
        for p in &map.players {
            let (x, y) = (p.position.x as u32, p.position.y as u32);
            assert!(map.heights.get(x, y) >= sea, "a start is in the sea");
        }
    }

    #[test]
    fn aoi_new_planet_makes_one_body_round_every_start() {
        let mut map = test_map(96);
        map.aoi = true;
        map.s.is_space_map = 1;
        map.aoi_opts = [8, 0, 2, 1, 0];
        map.players = vec![
            Player { position: Point::new(30.0, 48.0), index: 1, ..Player::default() },
            Player { position: Point::new(66.0, 48.0), index: 2, ..Player::default() },
        ];
        aoi_land(&mut map);
        for p in &map.players {
            let (x, y) = (p.position.x as u32, p.position.y as u32);
            assert_ne!(map.tiles.get(x, y) & 0x7fff, 0, "a start is in space");
        }
        // one body: the middle is land too
        assert_ne!(map.tiles.get(48, 48) & 0x7fff, 0, "the new planet is cut in two");
    }

    #[test]
    fn aoi_start_slots_form_a_crescent_in_front_of_the_capitol() {
        // the camera's side: +x, -y; distinct slots, each row further out
        let slots: Vec<Point> = (0..9).map(|k| aoi_start_slot(20.0, 20.0, k)).collect();
        for w in slots.windows(2) {
            assert!((w[0].x - w[1].x).abs() + (w[0].y - w[1].y).abs() > 0.05, "two slots coincide");
        }
        let mean = slots.iter().fold((0.0f32, 0.0f32), |a, p| (a.0 + p.x - 20.0, a.1 + p.y - 20.0));
        assert!(mean.0 > 0.0 && mean.1 < 0.0, "the crescent does not face the camera: {mean:?}");
        let near = aoi_start_slot(20.0, 20.0, 0);
        let far = aoi_start_slot(20.0, 20.0, 9);
        let r = |p: Point| ((p.x - 20.0) * (p.x - 20.0) + (p.y - 20.0) * (p.y - 20.0)).sqrt();
        assert!(r(far) > r(near) + 0.3, "the second row is not further out");
        // the option rides above the swamps
        assert_eq!(aoi_citizens_opt([0, -1, 2, 1 + 27, 1]), 1);
        assert_eq!(aoi_citizens_opt([0, -1, 2, 1, 1]), 0);
        assert_eq!(aoi_swamps_opt([0, -1, 2, 1 + 27, 1]), 0);
    }

    #[test]
    fn aoi_start_resources_apply_the_upstream_presets() {
        let mut s = crate::rmap::map::Settings::default();
        aoi_start_resources_apply(&mut s, 0);
        assert_eq!(s.resource_per_player, [0; 7], "none must clear the counts");
        assert_eq!(s.forests_per_player, 0);
        aoi_start_resources_apply(&mut s, 3);
        // stone 1, gold 2, iron 2, forage 2, herds 1, forests 3
        assert_eq!(s.resource_per_player[1], 2);
        assert_eq!(s.resource_per_player[6], 2);
        assert_eq!(s.resource_per_player[0], 1);
        assert_eq!(s.resource_per_player[3], 2);
        assert_eq!(s.resource_per_player[4], 1);
        assert_eq!(s.forests_per_player, 3);
        // the preset rides in the layout slot and leaves the layout alone
        let opts = [2 + 9 * (3 + 1), -1, 2, 1, 1];
        assert_eq!(aoi_layout(opts), 2);
        assert_eq!(aoi_start_resources(opts), 3);
        assert_eq!(aoi_start_resources([2, -1, 2, 1, 1]), -1);
    }

    #[test]
    fn aoi_swamps_carve_marsh_in_hot_wet_lands() {
        let run = |swamps: i32, seed: u32| {
            let mut map = test_map(96);
            map.aoi = true;
            map.s.seed = seed;
            map.s.min_int_elevation = -10;
            map.s.max_int_elevation = 10;
            map.s.land_elevation_threshold = 0.5;
            // layout 5 (one landmass), climate 1, zones 0, `swamps`
            map.aoi_opts = [5, 0, 2, 1 + 9 * swamps, 0];
            map.players = vec![Player { position: Point::new(48.0, 48.0), index: 1, ..Player::default() }];
            aoi_land(&mut map);
            aoi_swamps(&mut map)
        };
        // some seed finds a hot, wet plain; the option off never makes one
        let mut found = false;
        for seed in 1..=20 {
            found |= run(2, seed) > 0;
        }
        assert!(found, "no seed made a swamp");
        for seed in 1..=5 {
            assert_eq!(run(0, seed), 0, "swamps=0 made one");
        }
    }

    #[test]
    fn aoi_fjords_cut_inlets_from_the_shore() {
        let run = |fjords: i32, seed: u32| {
            let mut map = test_map(96);
            map.aoi = true;
            map.s.seed = seed;
            map.s.min_int_elevation = -10;
            map.s.max_int_elevation = 10;
            map.s.land_elevation_threshold = 0.5;
            // layout 5, rivers 0, no lakes or oases, `fjords`
            map.aoi_opts = [5, 0, 2, 1, 27 * fjords];
            map.players = vec![Player { position: Point::new(48.0, 48.0), index: 1, ..Player::default() }];
            aoi_land(&mut map);
            let sea = -(map.s.min_int_elevation as f32 / 20.0);
            let before = (0..96)
                .flat_map(|x| (0..96).map(move |y| (x, y)))
                .filter(|&(x, y)| map.tiles.get(x, y) & 0x7fff == 0 && map.heights.get(x, y) < sea)
                .count();
            let made = aoi_fjords(&mut map);
            let after = (0..96)
                .flat_map(|x| (0..96).map(move |y| (x, y)))
                .filter(|&(x, y)| map.tiles.get(x, y) & 0x7fff == 0 && map.heights.get(x, y) < sea)
                .count();
            (made, after > before)
        };
        let mut found = false;
        for seed in 1..=10 {
            let (made, carved) = run(2, seed);
            if made > 0 {
                assert!(carved, "a fjord made no water");
                found = true;
            }
        }
        assert!(found, "no seed made a fjord");
        assert_eq!(run(0, 1), (0, false), "fjords=0 made one");
    }

    #[test]
    fn aoi_hills_raise_land_away_from_the_start() {
        let run = |hills: i32| {
            let mut map = test_map(64);
            map.aoi = true;
            map.aoi_opts = [1, 0, 2 + 5 * hills, 1, 0];
            map.s.land_elevation_threshold = 0.5;
            map.players = vec![Player { position: Point::new(32.0, 32.0), index: 1, ..Player::default() }];
            aoi_land(&mut map);
            let before = map.heights.clone();
            aoi_hills(&mut map);
            let raised = (0..64)
                .flat_map(|x| (0..64).map(move |y| (x, y)))
                .filter(|&(x, y)| map.heights.get(x, y) > before.get(x, y) + 1e-6)
                .count();
            (raised, map.flat_tiles.get(32, 32))
        };
        assert_eq!(run(0).0, 0, "hills=0 raised land");
        assert!(run(2).0 > 0, "hills=2 raised nothing");
        // the start's flat disc is never raised
        assert_eq!(run(2).1, 1);
    }

    #[test]
    fn aoi_lakes_layout_carves_basins() {
        let run = |layout: i32, lakes: i32| {
            let mut map = test_map(64);
            map.aoi = true;
            map.s.min_int_elevation = -10;
            map.s.max_int_elevation = 10;
            map.s.land_elevation_threshold = 0.5;
            // rivers 0, lakes `lakes`
            map.aoi_opts = [layout, 0, 2, 1, lakes * 3];
            map.players = vec![Player { position: Point::new(32.0, 32.0), index: 1, ..Player::default() }];
            aoi_land(&mut map);
            aoi_lakes(&mut map);
            let sea = -(map.s.min_int_elevation as f32 / 20.0);
            (0..64)
                .flat_map(|x| (0..64).map(move |y| (x, y)))
                .filter(|&(x, y)| map.tiles.get(x, y) & 0x7fff == 0 && map.heights.get(x, y) < sea)
                .count()
        };
        let land = run(5, 0);
        let few = run(6, 0);
        let more = run(6, 2);
        assert!(few > land, "the lakes layout carved no basin (land {land}, few {few})");
        assert!(more > few, "more lakes carved no more (few {few}, more {more})");
    }
}
