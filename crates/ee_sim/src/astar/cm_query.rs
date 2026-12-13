//! The continent manager's queries over its records (EEAIContinentManager.cpp: the area lookups by tile, the
//! choke point lists, the connections, the largest and random areas, `InSameArea`, `GetContinent`) and its
//! `RemoveForestTile`, with `EEAIContinent::GetPathAreaAt` and `EEAIPathSector::GetPathAreaAt`. The C++ keeps the
//! CNTQ capture around each (the record of the outermost call) and the questions only the C++ can answer go through
//! `cm_io`'s host: an area's `Contains` (its hull test is captured), whether a map tile exists, `EEGetRandomInt`, a
//! forest's `RemoveTile` (a virtual that rebuilds its hull), the tiles' AI values, deleting a forest.
//!
//! RUST_PLAN 2.1: the C++'s loops (from the last element down where it walked down), its unchecked table reads as
//! checked ones that give none, the same host questions in the same order.

// `c_long`/`c_ulong` are 32 bits on Windows, 64 on LP64: their casts are needed on one or the other
#![allow(clippy::unnecessary_cast)]

use crate::astar::cm::{EeAStarCmRecord, EeAStarCmTable};
use crate::astar::cm_io::{self, EeAStarCmIo};
use crate::astar::continent::EeAStarContinentList;
use crate::astar::hull::EeHullPoint;
use crate::astar::objects;
use crate::astar::queries::{self, EeContinentSize};

/// `kContinentCategoryNone`, `Land`, `MapEdge`
pub const CATEGORY_NONE: u8 = 0;
pub const CATEGORY_LAND: u8 = 1;
pub const CATEGORY_MAP_EDGE: u8 = 5;
/// `kAIPathWaterBody`, `LandMass`, `SpaceRegion`, `NonSpace`
pub const PATH_WATER_BODY: i32 = 1;
pub const PATH_LAND_MASS: i32 = 2;
pub const PATH_SPACE_REGION: i32 = 3;
pub const PATH_NON_SPACE: i32 = 4;

/// tile (`i0`, `i1`) of the map exists (`gWorld.mMap && GetTileAtLocation`)
pub const EE_ASTAR_CM_HAS_TILE: i32 = 20;
/// `EEGetRandomInt(0, i0, *(URandom*)h0)`
pub const EE_ASTAR_CM_RANDOM: i32 = 21;
/// forest `h0`'s `RemoveTile((i0, i1))` (1/0)
pub const EE_ASTAR_CM_FOREST_REMOVE_TILE: i32 = 22;

fn host(op: i32, h: u64, i: [i64; 4]) -> i64 {
    let mut io = EeAStarCmIo { h: [h, 0], i };
    cm_io::call_host(op, &mut io)
}

/// The first of `ids` (walked from the last) whose object in table `t` contains the tile.
fn first_containing(r: &EeAStarCmRecord, t: EeAStarCmTable, ids: &[usize], x: i32, y: i32) -> u64 {
    for &id in ids.iter().rev() {
        let h = r.table_at(t, id);
        if h != 0 && cm_io::contains(h, x, y) {
            return h;
        }
    }
    0
}

fn continent_list(c: u64, list: EeAStarContinentList) -> Vec<usize> {
    objects::with_continent(c, |rec| {
        rec.lists().map_or(Vec::new(), |l| l.ids(list).iter().map(|&v| v as usize).collect())
    })
    .unwrap_or_default()
}

/// `GetChokePointAt(tile)`: a choke point of the tile's land continent that contains it.
pub fn choke_point_at(r: &EeAStarCmRecord, x: i32, y: i32) -> u64 {
    let c = r.continent_at(x, y);
    let Some(ids) = objects::with_continent(c, |rec| {
        (rec.category == CATEGORY_LAND)
            .then(|| rec.lists().map_or(Vec::new(), |l| l.choke_points().iter().map(|&v| v as usize).collect()))
    })
    .flatten() else {
        return 0;
    };
    first_containing(r, EeAStarCmTable::ChokePoints, &ids, x, y)
}

/// `GetChokePoints(id)`: continent `id`'s choke points (from its last), or every one (from the last) for id 0.
pub fn choke_points(r: &EeAStarCmRecord, id: u16) -> Vec<u64> {
    let c = r.table_at(EeAStarCmTable::Continents, id as usize);
    if c != 0 {
        let ids: Vec<i32> =
            objects::with_continent(c, |rec| rec.lists().map_or(Vec::new(), |l| l.choke_points().to_vec()))
                .unwrap_or_default();
        ids.iter().rev().map(|&i| r.table_at(EeAStarCmTable::ChokePoints, i as usize)).filter(|&h| h != 0).collect()
    } else if id == 0 {
        r.tables().tables[EeAStarCmTable::ChokePoints as usize].iter().rev().copied().filter(|&h| h != 0).collect()
    } else {
        Vec::new()
    }
}

/// `GetForestAt(tile)` / `GetHillAt(tile)`: the tile's continent's forest (hill) that contains it.
pub fn forest_at(r: &EeAStarCmRecord, x: i32, y: i32) -> u64 {
    match r.continent_at(x, y) {
        0 => 0,
        c => first_containing(r, EeAStarCmTable::Forests, &continent_list(c, EeAStarContinentList::Forests), x, y),
    }
}

pub fn hill_at(r: &EeAStarCmRecord, x: i32, y: i32) -> u64 {
    match r.continent_at(x, y) {
        0 => 0,
        c => first_containing(r, EeAStarCmTable::Hills, &continent_list(c, EeAStarContinentList::Hills), x, y),
    }
}

/// `EEAIContinent::GetPathAreaAt`: its path areas (from the last) holding the tile.
pub fn continent_path_area_at(r: &EeAStarCmRecord, c: u64, x: i32, y: i32) -> u64 {
    first_containing(r, EeAStarCmTable::PathAreas, &continent_list(c, EeAStarContinentList::PathAreas), x, y)
}

/// `EEAIPathSector::GetPathAreaAt`: the sector's path areas (from the last) holding the tile.
pub fn sector_path_area_at(r: &EeAStarCmRecord, s: u64, x: i32, y: i32) -> u64 {
    let ids: Vec<usize> = objects::with_sector(s, |sec| sec.lists.path_area_ids.iter().map(|&v| v as usize).collect())
        .unwrap_or_default();
    first_containing(r, EeAStarCmTable::PathAreas, &ids, x, y)
}

/// `GetPathAreaAt(tile)`: its sub sector's area when that is current, else found through the path sector
/// (through the continent while repairing); 0 off the map.
pub fn path_area_at(r: &EeAStarCmRecord, x: i32, y: i32) -> u64 {
    if host(EE_ASTAR_CM_HAS_TILE, 0, [x as i64, y as i64, 0, 0]) == 0 {
        return 0;
    }
    let sub = match r.sub_sector_id_at(x, y) {
        0 => 0,
        id => r.table_at(EeAStarCmTable::PathSubSectors, id as usize),
    };
    if let Some(path_area_id) = objects::with_sub(sub, |s, _| (!s.is_stale).then_some(s.path_area_id)).flatten() {
        let a = r.table_at(EeAStarCmTable::PathAreas, path_area_id as usize);
        if a != 0 {
            return a;
        }
    }
    if r.state != 2 {
        match r.sector_index(x, y).map(|i| r.table_at(EeAStarCmTable::PathSectors, i)) {
            Some(s) if s != 0 => sector_path_area_at(r, s, x, y),
            _ => 0,
        }
    } else {
        match r.continent_at(x, y) {
            0 => 0,
            c => continent_path_area_at(r, c, x, y),
        }
    }
}

/// `GetContinent(tile, kind)`: the region id of that kind of the tile's path area, 0 if none.
pub fn region_id_at(r: &EeAStarCmRecord, x: i32, y: i32, kind: i32) -> u16 {
    let a = path_area_at(r, x, y);
    objects::with_path_area(a, |p| match kind {
        PATH_WATER_BODY => p.water_body,
        PATH_LAND_MASS => p.land_mass,
        PATH_SPACE_REGION => p.space_region,
        PATH_NON_SPACE => p.surface_region,
        _ => 0,
    })
    .unwrap_or(0)
}

/// `InSameArea`: every tile with the first one's region id of that kind (true for none).
pub fn in_same_area(r: &EeAStarCmRecord, tiles: &[EeHullPoint], kind: i32) -> bool {
    let mut first = 0u16;
    for t in tiles {
        let id = region_id_at(r, t.x, t.y, kind);
        if first == 0 {
            first = id;
        }
        if id != first {
            return false;
        }
    }
    true
}

/// `AreConnected`: the same continent, or a non-zero equal chain number of the chain the flags need.
pub fn are_connected(first: u64, second: u64, flags: i32) -> bool {
    if first == second && first != 0 {
        return true;
    }
    if first == 0 || second == 0 {
        return false;
    }
    let chain = queries::connected_chain(flags);
    if chain < 0 {
        return false;
    }
    let a = objects::with_continent(first, |rec| rec.counts[chain as usize]).unwrap_or(0);
    let b = objects::with_continent(second, |rec| rec.counts[chain as usize]).unwrap_or(0);
    a != 0 && a == b
}

/// `GetLargestContinent(kind)`: the id of the largest continent of that category, 0 if none.
pub fn largest_continent(r: &EeAStarCmRecord, kind: i8) -> u16 {
    let continents = &r.tables().tables[EeAStarCmTable::Continents as usize];
    let sizes: Vec<EeContinentSize> = continents
        .iter()
        .map(|&c| {
            if c == 0 {
                EeContinentSize::default()
            } else {
                let category = objects::with_continent(c, |rec| rec.category).unwrap_or(0);
                EeContinentSize { present: true, category, size: cm_io::area_tile_count(c) }
            }
        })
        .collect();
    match queries::largest_continent(&sizes, kind) {
        -1 => 0,
        best => objects::with_continent(continents[best as usize], |rec| rec.id).unwrap_or(0),
    }
}

fn random_of(list: &[u64], random: u64) -> u64 {
    if list.is_empty() {
        return 0;
    }
    let k = host(EE_ASTAR_CM_RANDOM, random, [list.len() as i64 - 1, 0, 0, 0]);
    list.get(k as usize).copied().unwrap_or(0)
}

/// `GetRandomArea(kind, random, continent)`: one of the serial table's areas of that type whose hull center is on
/// that continent (any for 0).
pub fn random_area(r: &EeAStarCmRecord, kind: i32, random: u64, continent: u16) -> u64 {
    let mut list = Vec::new();
    for a in &r.tables().areas {
        let Some((area_type, center)) = objects::with_area(a.area, |rec, _| (rec.area_type, rec.hull_center)) else {
            continue;
        };
        if area_type == kind && (continent == 0 || r.continent_id_at(center.x, center.y) == continent) {
            list.push(a.area);
        }
    }
    random_of(&list, random)
}

/// `GetRandomContinent(kind, random)`: one of the continents (from the last) of that category (any but the map
/// edge for none).
pub fn random_continent(r: &EeAStarCmRecord, kind: u8, random: u64) -> u64 {
    let mut list = Vec::new();
    for &c in r.tables().tables[EeAStarCmTable::Continents as usize].iter().rev() {
        let Some(category) = objects::with_continent(c, |rec| rec.category) else {
            continue;
        };
        if (kind == CATEGORY_NONE && category != CATEGORY_MAP_EDGE) || category == kind {
            list.push(c);
        }
    }
    random_of(&list, random)
}

/// `RemoveForestTile`'s change once the tile has no wood left (`empty`): the tile leaves its forest, the AI values
/// of its 3x3 block drop by 10 (not below 0), an emptied forest goes (its continent's list, the table, the serial
/// table, the object).
pub fn remove_forest_tile(r: &mut EeAStarCmRecord, x: i32, y: i32, empty: bool) {
    let f = forest_at(r, x, y);
    if f == 0 || !empty {
        return;
    }
    host(EE_ASTAR_CM_FOREST_REMOVE_TILE, f, [x as i64, y as i64, 0, 0]);
    for (dx, dy) in [(0, 0), (-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
        let (tx, ty) = (x as i64 + dx, y as i64 + dy);
        let v = host(cm_io::EE_ASTAR_CM_AI_VALUE, 0, [tx, ty, 0, 0]);
        if v > 0 {
            host(cm_io::EE_ASTAR_CM_SET_AI_VALUE, 0, [tx, ty, (v - 10).max(0), 0]);
        }
    }
    crate::astar::world_view::write_world(|world| {
        let store = world.areas_mut();
        let Some(forest) = store.forest(f) else { return };
        let c = r.table_at(EeAStarCmTable::Continents, forest.rec.continent_id as usize);
        if forest.base.tiles.set.size() >= 1 || c == 0 {
            return;
        }
        let (id, serial) = (forest.rec.id, forest.base.area.serial);
        if let Some(continent) = store.continent_mut(c) {
            continent.rec.lists_mut().remove_id(EeAStarContinentList::Forests, id);
        }
        if let Some(slot) = r.tables_mut().tables[EeAStarCmTable::Forests as usize].get_mut(id as usize) {
            *slot = 0;
        }
        r.tables_mut().remove_area(serial);
        store.free_by_handle(f);
    });
}

// ---- the C interface

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections() {
        assert!(!are_connected(0, 0, 1));
        assert!(are_connected(7, 7, 0));
        assert!(!are_connected(7, 0, 1));
    }

    #[test]
    fn the_same_area_of_no_tiles() {
        let r = &mut EeAStarCmRecord::new();
        assert!(in_same_area(r, &[], PATH_LAND_MASS));
        assert!(choke_points(r, 3).is_empty());
        assert_eq!(largest_continent(r, 0), 0);
    }
}
