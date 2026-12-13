//! `RepairPathArea` (EEAIContinentManager.cpp 0x2372b): tile (x, y) changed kind, so it leaves its path area for
//! the largest same-kind neighbouring area (the others merged into it), its single neighbour's area or a new path
//! area; the sectors and sub sectors follow the new id, an emptied area goes. `repair` chooses (`repair_plan`,
//! `adjacent_area_id`); this does the bookkeeping over the records. The C++ answers through `cm_io`'s host what
//! needs the world or the objects' C++ geometry: the tile's kind and wall, its terrain, an area's `Create` and
//! `RemoveTile` (their hulls are captured), making and deleting a path area.
//!
//! RUST_PLAN 2.1: the C++'s order of every lookup (each `GetAdjacentAreaID` reads the tile and its eight neighbours
//! again: their `Contains` calls are captured), its loops from the last element down, its `std::sort`/`std::unique`.

// `c_long`/`c_ulong` are 32 bits on Windows, 64 on LP64: their casts are needed on one or the other
#![allow(clippy::unnecessary_cast)]

use crate::astar::cm::{EeAStarCmFree, EeAStarCmRecord, EeAStarCmTable};
use crate::astar::cm_io::{self, EeAStarCmIo};
use crate::astar::cm_query;
use crate::astar::continent::EeAStarContinentList;
use crate::astar::continent_grid::EePoint;
use crate::astar::hull::EeHullPoint;
use crate::astar::objects;
use crate::astar::repair::{self, EeAreaTile, NEIGHBOURS};

/// `EEAIGetTileKind((i0, i1))`
pub const EE_ASTAR_CM_TILE_KIND: i32 = 30;
/// `EEAIGetTileWallID((i0, i1))`
pub const EE_ASTAR_CM_WALL_ID: i32 = 31;
/// tile (`i0`, `i1`)'s terrain, -1 without a tile
pub const EE_ASTAR_CM_TERRAIN: i32 = 32;
/// area `h0`'s `Create` of the `i0` points at `h1` (`EeHullPoint`s)
pub const EE_ASTAR_CM_AREA_CREATE: i32 = 33;
/// area `h0`'s `RemoveTile((i0, i1))` (1/0; a forest's own)
pub const EE_ASTAR_CM_AREA_REMOVE_TILE: i32 = 34;

const TILE_FOREST: i32 = 4;
const TILE_WATER: i32 = 2;
const TILE_MAP_EDGE: i32 = 6;
const TILE_UNIT_OBSTACLE: i32 = 0xc;
const TERRAIN_DEEP_WATER: i64 = 1;
const TERRAIN_SHALLOW_WATER: i64 = 10;
const TERRAIN_SPACE: i64 = 12;

fn host(op: i32, h: [u64; 2], i: [i64; 4]) -> i64 {
    let mut io = EeAStarCmIo { h, i };
    cm_io::call_host(op, &mut io)
}

fn set_table(r: &mut EeAStarCmRecord, t: EeAStarCmTable, index: usize, h: u64) {
    if let Some(slot) = r.tables_mut().tables[t as usize].get_mut(index) {
        *slot = h;
    }
}

/// `EEAIAreaTileAt`: the tile as `repair` reads it, and its path area.
fn area_tile(r: &EeAStarCmRecord, x: i32, y: i32) -> (EeAreaTile, u64) {
    let terrain = host(EE_ASTAR_CM_TERRAIN, [0, 0], [x as i64, y as i64, 0, 0]);
    let mut t = EeAreaTile { tile: terrain >= 0, ..Default::default() };
    let mut a = 0;
    if t.tile {
        t.terrain = terrain as i32;
        a = cm_query::path_area_at(r, x, y);
    }
    t.area = a != 0;
    if a != 0 {
        let size = cm_io::area_tile_count(a);
        objects::with_path_area(a, |p| {
            t.id = p.id;
            t.continent = p.continent_id;
            t.kind = p.kind as i32;
            t.unit_id = p.unit_id as i32;
            t.size = size;
            t.land_mass = p.land_mass;
            t.water_body = p.water_body;
            t.space_region = p.space_region;
            t.surface_region = p.surface_region;
        });
    }
    (t, a)
}

/// `EEAIAreaNeighbours`: the eight neighbours in the C++'s order and their areas.
fn neighbours(r: &EeAStarCmRecord, x: i32, y: i32) -> ([EeAreaTile; 8], [u64; 8]) {
    let mut tiles = [EeAreaTile::default(); 8];
    let mut areas = [0u64; 8];
    for (k, (dx, dy)) in NEIGHBOURS.iter().enumerate() {
        let (t, a) = area_tile(r, x + *dx as i32, y + *dy as i32);
        tiles[k] = t;
        areas[k] = a;
    }
    (tiles, areas)
}

/// `GetAdjacentAreaID(kind, tile, area kind)`: the tile and its neighbours read again, then `repair`'s choice.
pub fn adjacent_area_id(r: &EeAStarCmRecord, kind: i32, x: i32, y: i32, area_kind: i32) -> u16 {
    if host(cm_io::EE_ASTAR_CM_MAP_SIZE, [0, 0], [0; 4]) < 0 {
        return 0;
    }
    let (centre, _) = area_tile(r, x, y);
    let (around, _) = neighbours(r, x, y);
    repair::adjacent_area_id(kind, area_kind, &centre, &around)
}

fn points_of(h: u64, out: &mut Vec<EeHullPoint>) {
    let list = cm_io::area_tile_points(h);
    out.clear();
    out.extend(list.iter().map(|p| EeHullPoint { x: p.x as i32, y: p.y as i32 }));
}

fn create(h: u64, tiles: &[EeHullPoint]) {
    crate::astar::cm_host::area_create_tiles(h, tiles);
}

/// The area goes: its continent's and sectors' lists, the sub sectors that named it take `new_id`, the serial table,
/// the table (its id freed), the object.
fn drop_area(r: &mut EeAStarCmRecord, old: u64, new_id: u16, sector_ids: &[u16], from_sector_table_index: bool) {
    crate::astar::world_view::write_world(|world| {
        let store = world.areas_mut();
        let Some(key) = store.id_of(old) else { return };
        let Some(area) = store.path_area_mut(key) else { return };
        let (old_id, serial) = (area.rec.id, area.base.area.serial);
        let c = r.table_at(EeAStarCmTable::Continents, area.rec.continent_id as usize);
        if let Some(continent) = store.continent_mut(c) {
            continent.rec.lists_mut().remove_id(EeAStarContinentList::PathAreas, old_id);
        }
        for &s in sector_ids.iter().rev() {
            let sector = r.table_at(EeAStarCmTable::PathSectors, s as usize);
            if let Some(sec) = store.sector_mut(sector) {
                sec.lists.remove_path_area_id(old_id);
                if from_sector_table_index {
                    sec.lists.add_path_area_id(new_id);
                }
            }
        }
        for &s in r.tables().tables[EeAStarCmTable::PathSubSectors as usize].iter().rev() {
            if let Some(sub) = store.sub_mut(s) {
                if sub.rec.path_area_id == old_id {
                    sub.rec.path_area_id = new_id;
                }
            }
        }
        r.tables_mut().remove_area(serial);
        set_table(r, EeAStarCmTable::PathAreas, old_id as usize, 0);
        r.tables_mut().free[EeAStarCmFree::PathAreas as usize].push(old_id);
        store.free(key);
    });
}

/// `RepairPathArea(tile)`.
pub fn repair_path_area(r: &mut EeAStarCmRecord, x: i32, y: i32) {
    let sub = match r.sub_sector_id_at(x, y) {
        0 => 0,
        id => r.table_at(EeAStarCmTable::PathSubSectors, id as usize),
    };
    let area = cm_query::path_area_at(r, x, y);
    let terrain = host(EE_ASTAR_CM_TERRAIN, [0, 0], [x as i64, y as i64, 0, 0]);
    let kind = host(EE_ASTAR_CM_TILE_KIND, [0, 0], [x as i64, y as i64, 0, 0]) as i32;
    let continent = r.continent_id_at(x, y);
    let Some((area_kind, area_continent_id)) = objects::with_path_area(area, |p| (p.kind, p.continent_id)) else {
        return;
    };
    if area_kind == kind {
        return;
    }
    if sub != 0 {
        objects::with_sub(sub, |s, _| s.is_stale = true);
    }
    let mut merged: Vec<u64> = Vec::new();
    let mut tiles: Vec<EeHullPoint> = Vec::new();
    let mut other: Vec<EeHullPoint> = Vec::new();
    let mut new_id: u16 = 0;
    let tile = EeHullPoint { x, y };
    if terrain >= 0 {
        let (around, areas) = neighbours(r, x, y);
        let wall = if kind == TILE_UNIT_OBSTACLE {
            host(EE_ASTAR_CM_WALL_ID, [0, 0], [x as i64, y as i64, 0, 0]) as i32
        } else {
            -1
        };
        let plan = repair::repair_plan(kind, area_continent_id, continent, wall, &around);
        if plan.action == repair::REPAIR_JOIN {
            let best = areas[plan.target as usize];
            points_of(best, &mut tiles);
            objects::with_area(best, |_, set| set.set.insert(EePoint { x: x as i32, y: y as i32 }));
            tiles.push(tile);
            for k in 0..plan.merged_count as usize {
                let o = areas[plan.merged[k] as usize];
                merged.push(o);
                points_of(o, &mut other);
                tiles.extend_from_slice(&other);
            }
            create(best, &tiles);
            new_id = objects::with_path_area(best, |p| p.id).unwrap_or(0);
        } else if plan.action == repair::REPAIR_SINGLE {
            let single = areas[plan.target as usize];
            points_of(single, &mut tiles);
            tiles.push(tile);
            create(single, &tiles);
            new_id = objects::with_path_area(single, |p| p.id).unwrap_or(0);
        } else {
            let single = objects::new_object(EeAStarCmTable::PathAreas);
            let id = r.new_path_area_id();
            r.last_serial = r.last_serial.wrapping_add(1);
            let serial = r.last_serial;
            let wall = if kind == TILE_UNIT_OBSTACLE {
                Some(host(EE_ASTAR_CM_WALL_ID, [0, 0], [x as i64, y as i64, 0, 0]) as i32)
            } else {
                None
            };
            let region = |r: &mut EeAStarCmRecord, which: i32| -> u16 {
                let found = adjacent_area_id(r, which as i32, x, y, kind);
                if found != 0 {
                    return found;
                }
                let next = match which {
                    cm_query::PATH_SPACE_REGION => &mut r.next_space_region,
                    cm_query::PATH_NON_SPACE => &mut r.next_surface_region,
                    cm_query::PATH_WATER_BODY => &mut r.next_water_body,
                    _ => &mut r.next_land_mass,
                };
                let id = *next as u16;
                *next = next.wrapping_add(1);
                id
            };
            let space_region = (terrain == TERRAIN_SPACE).then(|| region(r, cm_query::PATH_SPACE_REGION));
            let surface_region = (terrain != TERRAIN_SPACE).then(|| region(r, cm_query::PATH_NON_SPACE));
            let mut water_body = None;
            let mut land_mass = None;
            if terrain == TERRAIN_DEEP_WATER {
                water_body = Some(region(r, cm_query::PATH_WATER_BODY));
            } else if kind != TILE_FOREST {
                land_mass = Some(region(r, cm_query::PATH_LAND_MASS));
                if (terrain == TERRAIN_DEEP_WATER || terrain == TERRAIN_SHALLOW_WATER)
                    && (kind == TILE_WATER || (kind > TILE_MAP_EDGE && kind <= TILE_UNIT_OBSTACLE))
                {
                    water_body = Some(region(r, cm_query::PATH_WATER_BODY));
                }
            }
            let continent_id = r.continent_id_at(x, y);
            objects::with_path_area(single, |p| {
                p.continent_id = continent_id;
                p.kind = kind as i32;
                p.id = id;
                if let Some(w) = wall {
                    p.unit_id = w;
                }
                if let Some(sr) = space_region {
                    p.space_region = sr;
                }
                if let Some(sr) = surface_region {
                    p.surface_region = sr;
                }
                if let Some(wb) = water_body {
                    p.water_body = wb;
                }
                if let Some(lm) = land_mass {
                    p.land_mass = lm;
                }
            });
            objects::with_area(single, |a, _| a.serial = serial);
            tiles.push(tile);
            create(single, &tiles);
            let areas_table = &mut r.tables_mut().tables[EeAStarCmTable::PathAreas as usize];
            if id as usize >= areas_table.len() {
                areas_table.push(single);
            } else {
                areas_table[id as usize] = single;
            }
            new_id = id;
            r.tables_mut().add_area(serial, single);
            let c = r.continent_at(x, y);
            if c != 0 {
                objects::with_continent(c, |rec| rec.lists_mut().add_id(EeAStarContinentList::PathAreas, id));
            }
        }
    }
    // the merged areas hand their sectors and sub sectors to the new id
    let mut sector_ids: Vec<u16> = Vec::new();
    for &old in merged.iter().rev() {
        let ids = objects::with_path_area(old, |p| p.sector_ids().to_vec()).unwrap_or_default();
        sector_ids.extend_from_slice(&ids);
        drop_area(r, old, new_id, &ids, true);
    }
    // the tile leaves its old area; an emptied area goes
    host(EE_ASTAR_CM_AREA_REMOVE_TILE, [area, 0], [x as i64, y as i64, 0, 0]);
    let empty_ids = (cm_io::area_tile_count(area) == 0)
        .then(|| objects::with_path_area(area, |p| p.sector_ids().to_vec()).unwrap_or_default());
    if let Some(ids) = empty_ids {
        drop_area(r, area, new_id, &ids, false);
    }
    // the new area joins the tile's sector and the merged areas' sectors
    let new_area = r.table_at(EeAStarCmTable::PathAreas, new_id as usize);
    if new_area == 0 {
        return;
    }
    let join = |r: &mut EeAStarCmRecord, s: u64| {
        if let Some(sid) = objects::with_sector(s, |sec| {
            sec.lists.add_path_area_id(new_id);
            sec.id
        }) {
            objects::with_path_area(new_area, |p| p.add_sector_id(sid));
        }
        let _ = r;
    };
    if let Some(s) = r.sector_index(x, y).map(|i| r.table_at(EeAStarCmTable::PathSectors, i)) {
        if s != 0 {
            join(r, s);
        }
    }
    sector_ids.sort();
    sector_ids.dedup();
    for &id in sector_ids.iter().rev() {
        let s = r.table_at(EeAStarCmTable::PathSectors, id as usize);
        if s != 0 {
            join(r, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_are_the_cpps_order() {
        assert_eq!(NEIGHBOURS[0], (-1, -1));
        assert_eq!(NEIGHBOURS[7], (1, 1));
    }

    #[test]
    fn no_area_no_change() {
        let r = &mut EeAStarCmRecord::new();
        repair_path_area(r, 3, 4);
        assert_eq!(r.last_serial, 0);
        assert_eq!(adjacent_area_id(r, 1, 3, 4, 2), 0);
    }
}
