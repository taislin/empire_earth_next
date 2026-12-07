//! The continent manager's build steps that store into its records (EEAIContinentManager.cpp): what
//! `CreateContinentGrid` keeps of `continent_grid`'s grid (the continent ids, the adjacency matrix, the neighbours,
//! the shore lists, each continent's shore tiles), `UpdateTileValues` over `tile_values` (the tile value grid and the
//! map tiles' AI values), and `EEAIRectangleArea::UpdateContinents` (a scenario area's tiles by continent category,
//! the continent with most of them). The map's tiles, their terrain, their wood and their AI values are the C++'s
//! (`cm_io`'s host).
//!
//! RUST_PLAN 2.1: the C++'s loops and their orders (the tile values from the last tile down; the rectangle's
//! columns, then its rows; the counts' `std::map` by id, the first most-counted id kept).

// `c_long`/`c_ulong` are 32 bits on Windows, 64 on LP64: their casts are needed on one or the other
#![allow(clippy::unnecessary_cast)]

use crate::astar::cm::{EeAStarCmRecord, EeAStarCmShore, EeAStarCmTable};
use crate::astar::cm_io::{self, EeAStarCmIo};
use crate::astar::continent_grid::{ContinentGrid, EePoint};
use crate::astar::hull::EeHullPoint;
use crate::astar::objects;
use crate::astar::tile_values;

/// tile (`i0`, `i1`)'s `GetResourceWeight` (10 per wood unit)
pub const EE_ASTAR_CM_RESOURCE_WEIGHT: i32 = 40;

const CATEGORY_LAND: u8 = 1;
const CATEGORY_WATER: u8 = 2;
const CATEGORY_SPACE: u8 = 4;

fn host(op: i32, i: [i64; 4]) -> i64 {
    let mut io = EeAStarCmIo { h: [0, 0], i };
    cm_io::call_host(op, &mut io)
}

fn hull_point(p: EePoint) -> EeHullPoint {
    EeHullPoint { x: p.x as i32, y: p.y as i32 }
}

impl EeAStarCmRecord {
    /// `CreateContinentGrid`'s store: the grid's continent ids and adjacency into the record's grids (made before, of
    /// the map's tiles and the continent count squared), each neighbour pair onto its continent, the shore and ice shore
    /// lists, each continent's shore tiles.
    pub fn apply_continent_grid(&mut self, grid: ContinentGrid) {
        if let Some(g) = self.continent_ids.as_mut() {
            for (k, &id) in grid.ids.iter().enumerate() {
                if let Some(v) = g.get_mut(k) {
                    *v = id;
                }
            }
        }
        if let Some(g) = self.tile_flags.as_mut() {
            for (k, &f) in grid.flags.iter().enumerate() {
                if let Some(v) = g.get_mut(k) {
                    *v = f != 0;
                }
            }
        }
        for pair in &grid.neighbors {
            let c = self.table_at(EeAStarCmTable::Continents, pair.id as usize);
            let other = self.table_at(EeAStarCmTable::Continents, pair.neighbor as usize);
            objects::with_continent(c, |rec| rec.lists_mut().neighbors_mut().push(other));
        }
        let shore: Vec<EeHullPoint> = grid.shore.iter().map(|&p| hull_point(p)).collect();
        let ice: Vec<EeHullPoint> = grid.ice_shore.iter().map(|&p| hull_point(p)).collect();
        self.tables_mut().shore[EeAStarCmShore::Shore as usize] = shore;
        self.tables_mut().shore[EeAStarCmShore::IceShore as usize] = ice;
        for s in &grid.continent_shore {
            let c = self.table_at(EeAStarCmTable::Continents, s.id as usize);
            objects::with_continent(c, |rec| rec.lists_mut().add_shore_tile(hull_point(s.tile)));
        }
    }
}

impl EeAStarCmRecord {
    /// `UpdateTileValues(water)`: every tile's terrain (and, for the land pass, its wood weight) to `tile_values`; the
    /// non-zero values into the tile value grid and the map tiles' AI values; the ice shore list emptied.
    pub fn update_tile_values(&mut self, water: bool) {
        let size = self.width as i64;
        let count = (size.max(0) * size.max(0)) as usize;
        let mut terrain = vec![0i32; count];
        let mut weights = vec![0i32; if water { 0 } else { count }];
        for x in (0..size).rev() {
            for y in (0..size).rev() {
                let at = (x * size + y) as usize;
                terrain[at] = host(crate::astar::cm_repair::EE_ASTAR_CM_TERRAIN, [x, y, 0, 0]) as i32;
                if !water {
                    weights[at] = host(EE_ASTAR_CM_RESOURCE_WEIGHT, [x, y, 0, 0]) as i32;
                }
            }
        }
        let points = |list: &[EeHullPoint]| -> Vec<EePoint> {
            list.iter().map(|p| EePoint { x: p.x as i32, y: p.y as i32 }).collect()
        };
        let shore = points(&self.tables().shore[EeAStarCmShore::Shore as usize]);
        let ice = points(&self.tables().shore[EeAStarCmShore::IceShore as usize]);
        let mut values = vec![0i32; count];
        let mut bytes = vec![0i8; count];
        let world = tile_values::TileWorld {
            size: size as i32,
            terrain: &terrain,
            water,
            shore: &shore,
            ice_shore: &ice,
            weights: &weights,
        };
        tile_values::update_tile_values(&world, &mut values, &mut bytes);
        let width = self.width;
        for x in (0..size).rev() {
            for y in (0..size).rev() {
                let at = (x * size + y) as usize;
                if values[at] == 0 {
                    continue;
                }
                let cell = width.wrapping_mul(x as u32).wrapping_add(y as u32) as usize;
                if let Some(g) = self.tile_values.as_mut() {
                    if let Some(v) = g.get_mut(cell) {
                        *v = values[at] as i32;
                    }
                }
                host(cm_io::EE_ASTAR_CM_SET_AI_VALUE, [x, y, bytes[at] as i64, 0]);
            }
        }
        self.tables_mut().shore[EeAStarCmShore::IceShore as usize].clear();
    }

    /// `EEAIRectangleArea::UpdateContinents`: its tiles on the map counted by their continent's category, the
    /// continent with most of them (the lowest id on a tie, 0 for none) stored and returned.
    pub fn rect_update_continents(&self, area: u64) -> u16 {
        let Some((left, right, top, bottom)) = objects::with_rect(area, |rec| {
            rec.num_land_tiles = 0;
            rec.num_water_tiles = 0;
            rec.num_space_tiles = 0;
            (rec.rect.left, rec.rect.right, rec.rect.top, rec.rect.bottom)
        }) else {
            return 0;
        };
        let mut counts: std::collections::BTreeMap<u16, i32> = std::collections::BTreeMap::new();
        let (mut land, mut water, mut space) = (0i32, 0i32, 0i32);
        let mut x = left;
        while x <= right {
            let mut y = top;
            while y <= bottom {
                if host(crate::astar::cm_repair::EE_ASTAR_CM_TERRAIN, [x as i64, y as i64, 0, 0]) >= 0 {
                    let id = self.continent_id_at(x, y);
                    let c = if id != 0 { self.table_at(EeAStarCmTable::Continents, id as usize) } else { 0 };
                    if let Some((cat, cid)) = objects::with_continent(c, |cr| (cr.category, cr.id)) {
                        match cat {
                            CATEGORY_LAND => land += 1,
                            CATEGORY_WATER => water += 1,
                            CATEGORY_SPACE => space += 1,
                            _ => {}
                        }
                        *counts.entry(cid).or_insert(0) += 1;
                    }
                }
                y += 1;
            }
            x += 1;
        }
        let mut best = 0u16;
        let mut most: i32 = 0;
        for (&id, &n) in &counts {
            if n > most {
                most = n;
                best = id;
            }
        }
        objects::with_rect(area, |rec| {
            rec.num_land_tiles = land;
            rec.num_water_tiles = water;
            rec.num_space_tiles = space;
            rec.continent_id = best;
        });
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_values_of_an_empty_map() {
        let r = &mut EeAStarCmRecord::new();
        r.tables_mut().shore[EeAStarCmShore::IceShore as usize].push(EeHullPoint { x: 1, y: 1 });
        r.update_tile_values(true);
        assert!(r.tables().shore[EeAStarCmShore::IceShore as usize].is_empty());
    }
}
