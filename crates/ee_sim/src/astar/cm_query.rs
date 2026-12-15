//! Continent and area queries. Preserve reverse traversal and query capture order.
#![allow(clippy::unnecessary_cast)]

use crate::astar::cm::{EeAStarCmRecord, EeAStarCmTable};
use crate::astar::cm_io;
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

/// The first of `ids` (walked from the last) whose object in table `t` contains `pt` in `world`.
fn first_containing_in(
    world: &crate::World,
    r: &EeAStarCmRecord,
    t: EeAStarCmTable,
    ids: &[usize],
    pt: crate::astar::continent_grid::EePoint,
) -> u64 {
    for &id in ids.iter().rev() {
        let h = r.table_at(t, id);
        if h != 0 && crate::astar::cm_host::contains_in(world, h, pt) {
            return h;
        }
    }
    0
}

fn continent_list_in(world: &crate::World, c: u64, list: EeAStarContinentList) -> Vec<usize> {
    world
        .areas()
        .continent(c)
        .and_then(|o| o.rec.lists())
        .map_or_else(Vec::new, |l| l.ids(list).iter().map(|&v| v as usize).collect())
}

/// `GetChokePointAt(tile)` in `world`: a choke point of the tile's land continent that contains it.
pub fn choke_point_at_in(world: &crate::World, r: &EeAStarCmRecord, pt: crate::astar::continent_grid::EePoint) -> u64 {
    let c = r.continent_at_in(world, pt);
    let Some(ids) = world.areas().continent(c).and_then(|o| {
        (o.rec.category == CATEGORY_LAND)
            .then(|| o.rec.lists().map_or_else(Vec::new, |l| l.choke_points().iter().map(|&v| v as usize).collect()))
    }) else {
        return 0;
    };
    first_containing_in(world, r, EeAStarCmTable::ChokePoints, &ids, pt)
}

/// `GetChokePointAt(tile)`: a choke point of the tile's land continent that contains it.
pub fn choke_point_at(r: &EeAStarCmRecord, x: i32, y: i32) -> u64 {
    crate::astar::world_view::read_world(|world| {
        choke_point_at_in(world, r, crate::astar::continent_grid::EePoint { x, y })
    })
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

/// `GetForestAt(tile)` / `GetHillAt(tile)` in `world`: the tile's continent's forest (hill) that contains it.
pub fn forest_at_in(world: &crate::World, r: &EeAStarCmRecord, pt: crate::astar::continent_grid::EePoint) -> u64 {
    match r.continent_at_in(world, pt) {
        0 => 0,
        c => first_containing_in(
            world,
            r,
            EeAStarCmTable::Forests,
            &continent_list_in(world, c, EeAStarContinentList::Forests),
            pt,
        ),
    }
}

pub fn forest_at(r: &EeAStarCmRecord, x: i32, y: i32) -> u64 {
    crate::astar::world_view::read_world(|world| forest_at_in(world, r, crate::astar::continent_grid::EePoint { x, y }))
}

pub fn hill_at_in(world: &crate::World, r: &EeAStarCmRecord, pt: crate::astar::continent_grid::EePoint) -> u64 {
    match r.continent_at_in(world, pt) {
        0 => 0,
        c => first_containing_in(
            world,
            r,
            EeAStarCmTable::Hills,
            &continent_list_in(world, c, EeAStarContinentList::Hills),
            pt,
        ),
    }
}

pub fn hill_at(r: &EeAStarCmRecord, x: i32, y: i32) -> u64 {
    crate::astar::world_view::read_world(|world| hill_at_in(world, r, crate::astar::continent_grid::EePoint { x, y }))
}

/// `EEAIContinent::GetPathAreaAt` in `world`: its path areas (from the last) holding `pt`.
pub fn continent_path_area_at_in(
    world: &crate::World,
    r: &EeAStarCmRecord,
    c: u64,
    pt: crate::astar::continent_grid::EePoint,
) -> u64 {
    first_containing_in(
        world,
        r,
        EeAStarCmTable::PathAreas,
        &continent_list_in(world, c, EeAStarContinentList::PathAreas),
        pt,
    )
}

/// `EEAIContinent::GetPathAreaAt`: its path areas (from the last) holding the tile.
pub fn continent_path_area_at(r: &EeAStarCmRecord, c: u64, x: i32, y: i32) -> u64 {
    crate::astar::world_view::read_world(|world| {
        continent_path_area_at_in(world, r, c, crate::astar::continent_grid::EePoint { x, y })
    })
}

/// `EEAIPathSector::GetPathAreaAt` in `world`: the sector's path areas (from the last) holding `pt`.
pub fn sector_path_area_at_in(
    world: &crate::World,
    r: &EeAStarCmRecord,
    s: u64,
    pt: crate::astar::continent_grid::EePoint,
) -> u64 {
    let ids: Vec<usize> = world
        .areas()
        .sector(s)
        .map_or_else(Vec::new, |sec| sec.lists.path_area_ids.iter().map(|&v| v as usize).collect());
    first_containing_in(world, r, EeAStarCmTable::PathAreas, &ids, pt)
}

/// `EEAIPathSector::GetPathAreaAt`: the sector's path areas (from the last) holding the tile.
pub fn sector_path_area_at(r: &EeAStarCmRecord, s: u64, x: i32, y: i32) -> u64 {
    crate::astar::world_view::read_world(|world| {
        sector_path_area_at_in(world, r, s, crate::astar::continent_grid::EePoint { x, y })
    })
}

/// `GetPathAreaAt(tile)` in `world`: its sub sector's area when that is current, else found through the path sector
/// (through the continent while repairing); 0 off the map.
pub fn path_area_at_in(world: &crate::World, r: &EeAStarCmRecord, pt: crate::astar::continent_grid::EePoint) -> u64 {
    if !crate::astar::cm_host::has_tile_in(world, pt) {
        return 0;
    }
    let sub = match r.sub_sector_id_at_in(world, pt) {
        0 => 0,
        id => r.table_at(EeAStarCmTable::PathSubSectors, id as usize),
    };
    if let Some(path_area_id) = world.areas().sub(sub).and_then(|s| (!s.is_stale).then_some(s.path_area_id)) {
        let a = r.table_at(EeAStarCmTable::PathAreas, path_area_id as usize);
        if a != 0 {
            return a;
        }
    }
    if r.state != 2 {
        match r.sector_index(pt.x, pt.y).map(|i| r.table_at(EeAStarCmTable::PathSectors, i)) {
            Some(s) if s != 0 => sector_path_area_at_in(world, r, s, pt),
            _ => 0,
        }
    } else {
        match r.continent_at_in(world, pt) {
            0 => 0,
            c => continent_path_area_at_in(world, r, c, pt),
        }
    }
}

pub fn path_area_at(r: &EeAStarCmRecord, x: i32, y: i32) -> u64 {
    crate::astar::world_view::read_world(|world| {
        path_area_at_in(world, r, crate::astar::continent_grid::EePoint { x, y })
    })
}

/// `GetContinent(tile, region)` in `world`: the region id of `region` of the tile's path area, 0 if none.
pub fn region_id_at_in(
    world: &crate::World,
    r: &EeAStarCmRecord,
    pt: crate::astar::continent_grid::EePoint,
    region: i32,
) -> u16 {
    let a = path_area_at_in(world, r, pt);
    world.areas().path_area(a).map_or(0, |o| match region {
        PATH_WATER_BODY => o.rec.water_body,
        PATH_LAND_MASS => o.rec.land_mass,
        PATH_SPACE_REGION => o.rec.space_region,
        PATH_NON_SPACE => o.rec.surface_region,
        _ => 0,
    })
}

/// `GetContinent(tile, kind)`: the region id of that kind of the tile's path area, 0 if none.
pub fn region_id_at(r: &EeAStarCmRecord, x: i32, y: i32, kind: i32) -> u16 {
    crate::astar::world_view::read_world(|world| {
        region_id_at_in(world, r, crate::astar::continent_grid::EePoint { x, y }, kind)
    })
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
pub(super) fn are_connected(areas: &objects::AreaTable, first: u64, second: u64, flags: i32) -> bool {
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
    let count = |h| match areas.payload(h) {
        Some(objects::AreaPayload::Continent(c)) => c.rec.counts[chain as usize],
        _ => 0,
    };
    let a = count(first);
    a != 0 && a == count(second)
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

fn random_of(list: &[u64], draw: impl FnOnce() -> f32) -> u64 {
    if list.is_empty() {
        return 0;
    }
    // EEGetRandomInt rounds to nearest even and clamps the exclusive upper bound.
    let limit = list.len() as i32;
    let k = ee_base::random::float_to_long(draw() * limit as f32).min(limit - 1);
    list.get(k as usize).copied().unwrap_or(0)
}

/// `GetRandomArea(kind, random, continent)`: one of the serial table's areas of that type whose hull center is on
/// that continent (any for 0).
pub fn random_area(r: &EeAStarCmRecord, kind: i32, continent: u16, random: &ee_base::random::RandomStream) -> u64 {
    let mut list = Vec::new();
    for a in &r.tables().areas {
        let Some((area_type, center)) = objects::with_area(a.area, |rec, _| (rec.area_type, rec.hull_center)) else {
            continue;
        };
        if area_type == kind && (continent == 0 || r.continent_id_at(center.x, center.y) == continent) {
            list.push(a.area);
        }
    }
    random_of(&list, || random.generate())
}

/// `GetRandomContinent(kind, random)`: one of the continents (from the last) of that category (any but the map
/// edge for none).
pub fn random_continent(r: &EeAStarCmRecord, kind: u8, random: &ee_base::random::RandomStream) -> u64 {
    let mut list = Vec::new();
    for &c in r.tables().tables[EeAStarCmTable::Continents as usize].iter().rev() {
        let Some(category) = objects::with_continent(c, |rec| rec.category) else {
            continue;
        };
        if (kind == CATEGORY_NONE && category != CATEGORY_MAP_EDGE) || category == kind {
            list.push(c);
        }
    }
    random_of(&list, || random.generate())
}

/// `RemoveForestTile`'s change once the tile has no wood left (`empty`): the tile leaves its forest, the AI values
/// of its 3x3 block drop by 10 (not below 0), an emptied forest goes (its continent's list, the table, the serial
/// table, the object).
pub fn remove_forest_tile(r: &mut EeAStarCmRecord, x: i32, y: i32, empty: bool) {
    let f = forest_at(r, x, y);
    if f == 0 || !empty {
        return;
    }
    crate::astar::cm_host::remove_tile(f, x, y);
    crate::astar::world_view::write_world(|world| {
        for (dx, dy) in [(0, 0), (-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
            let (tx, ty) = (x as i64 + dx, y as i64 + dy);
            let v = crate::astar::cm_host::ai_value(world, tx as i32, ty as i32);
            if v > 0 {
                crate::astar::cm_host::set_ai_value(world, tx as i32, ty as i32, (v - 10).max(0));
            }
        }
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
        let areas = objects::AreaTable::default();
        assert!(!are_connected(&areas, 0, 0, 1));
        assert!(are_connected(&areas, 7, 7, 0));
        assert!(!are_connected(&areas, 7, 0, 1));
    }

    #[test]
    fn the_same_area_of_no_tiles() {
        let r = &mut EeAStarCmRecord::new();
        assert!(in_same_area(r, &[], PATH_LAND_MASS));
        assert!(choke_points(r, 3).is_empty());
        assert_eq!(largest_continent(r, 0), 0);
    }
}

#[test]
fn random_selection_preserves_draw_count_and_rounding() {
    assert_eq!(random_of(&[], || panic!("no draw for an empty list")), 0);
    let mut rng = ee_base::random::EeURandom::default();
    let mut reference = rng;
    for size in [1, 2, 3, 17, 101] {
        let list: Vec<_> = (1..=size as u64).collect();
        for _ in 0..64 {
            let chosen = random_of(&list, || rng.generate());
            assert_eq!(chosen, list[reference.generate_int(0, size - 1) as usize]);
            assert_eq!(rng.seed, reference.seed);
        }
    }
    assert_eq!(random_of(&[10, 20], || 1.), 20);
}
