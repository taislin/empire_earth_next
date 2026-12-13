//! The continent manager's inline lookups the C++ header wrote out (ee/EEAIContinentManager.h: the tile and unit
//! overloads of GetContinentID, GetContinentAt, GetPathSector, GetPathSubSectorID, GetPathSubSectorAt, the area
//! lookups by a unit, CanGetToUnit) and the list fillers of its members that hand back vectors (the adjacent ids,
//! the choke points, the tiles next to an area): each member is now one call of these. A unit is its handle, read
//! through the world's views (its tile); none of these writes a capture record of its own (the CNTQ records are
//! the queries' they call, in the order the C++ called them).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::astar::cm::{EeAStarCmRecord, EeAStarCmTable};
use crate::astar::cm_queries::{self, CmArea};
use crate::astar::continent_grid::EePoint;

/// A unit's tile (the C++ `ee_astar_unit_tile`).
fn unit_tile(unit: u64) -> (i32, i32) {
    let t = cm_queries::unit_tile(unit);
    (t.x as i32, t.y as i32)
}

impl EeAStarCmRecord {
    /// The continent of id `id` (`GetContinentAt`'s second half): 0 for id 0 or past the table.
    pub fn continent_of_id(&self, id: u16) -> u64 {
        if id == 0 {
            0
        } else {
            self.table_at(EeAStarCmTable::Continents, id as usize)
        }
    }

    /// The path sector at tile (x, y) (`GetPathSector(tile)`): 0 off the map.
    pub fn sector_at(&self, x: i32, y: i32) -> u64 {
        self.sector_index(x, y).map_or(0, |i| self.table_at(EeAStarCmTable::PathSectors, i))
    }

    /// The sub sector of id `id` (`GetPathSubSectorAt`'s second half): 0 for id 0.
    pub fn sub_sector_of_id(&self, id: u16) -> u64 {
        if id == 0 {
            0
        } else {
            self.table_at(EeAStarCmTable::PathSubSectors, id as usize)
        }
    }

    /// `GetContinentID(unit)`: the id at the unit's tile (0 off the grid).
    pub fn unit_continent_id(&self, unit: u64) -> u16 {
        let (x, y) = unit_tile(unit);
        self.continent_id_at(x, y)
    }

    /// `GetContinentAt(x, y)`: the continent at the tile (0 if none).
    pub fn continent_at(&self, x: i32, y: i32) -> u64 {
        self.continent_of_id(self.continent_id_at(x, y))
    }

    /// `GetContinentAt(unit)`: the continent at the unit's tile (0 off the grid or none).
    pub fn unit_continent_at(&self, unit: u64) -> u64 {
        let (x, y) = unit_tile(unit);
        self.continent_at(x, y)
    }

    /// `GetContinent(unit, kind)`: the region id of kind `kind` at the unit's tile (with its CNTQ record).
    pub fn unit_region_id(&self, unit: u64, kind: i32) -> u16 {
        let (x, y) = unit_tile(unit);
        self.region_id(x, y, kind)
    }

    /// The area lookups by a unit (`GetChokePointAt`, `GetForestAt`, `GetPathAreaAt` of a unit) at its tile.
    pub fn unit_area_at(&self, kind: CmArea, unit: u64) -> u64 {
        let (x, y) = unit_tile(unit);
        self.area_at(kind, x, y)
    }

    /// `GetPathSubSectorAt(x, y)`: the sub sector at the tile (0 if none).
    pub fn sub_sector_at(&self, x: i32, y: i32) -> u64 {
        self.sub_sector_of_id(self.sub_sector_id_at(x, y))
    }
}

/// `CanGetToUnit(unit, target)`: `CanGetTo(unit, the target's tile)`.
#[cfg(not(test))]
pub fn can_get_to_unit(unit: u64, target: u64) -> bool {
    let (x, y) = unit_tile(target);
    // SAFETY: live unit handle
    crate::astar::cm_unit::can_get_to_unit_safe(unit, (x, y))
}

/// `EEAIContinentManager::Clear(map)` of the registered manager: with the world's influence region size (0 without
/// the table; was EEAIContinentSave.cpp's).
///
/// # Safety
/// As [`cm_passes::clear`](crate::astar::cm_passes::clear).
#[cfg(not(test))]
pub fn clear_world(map: u64) {
    crate::astar::cm_passes::clear(map, crate::astar::modifier_obj::influence_region_size() as i32);
}

/// `EEAIContinentManager::BuildRegions(map)` of the registered manager: the world's region size; the continent ids
/// are kept but in a small game (the map's `mL195610` under 0x4b, under 5 players and a population limit under
/// 1000).
///
/// # Safety
/// As [`cm_passes::build_regions`](crate::astar::cm_passes::build_regions); `map` is the live `EEMap*`.
#[cfg(not(test))]
pub fn build_regions_world(map: u64) {
    let small = {
        let t = crate::astar::world_view::token();
        crate::world::WorldView::global(&t).is_some_and(|w| {
            let side: i32 = if map != 0 { w.map().map_or(0, |m| m.as_map().rts.mL195610) } else { 0 };
            side < 0x4b && w.num_players() < 5 && w.population_limit() < 1000
        })
    };
    let (inputs, ids) = crate::scenario::entry::region_inputs();
    crate::astar::cm_passes::build_regions(
        map,
        crate::astar::modifier_obj::influence_region_size() as i32,
        &inputs,
        &ids,
        !small,
    );
}

/// The physics RNG is a host callback and may touch the world itself. Copy
/// the sparse runs before drawing so a nested call cannot alias the area.
pub(super) fn area_random_point(area: u64, mut draw: impl FnMut() -> f32) -> crate::astar::hull::EeHullPoint {
    let tiles = crate::world::game_hooks::with_world(|world| {
        let record = crate::astar::objects::area_ref_in(world.areas(), world.towns(), area)?;
        let set = &record.tiles.set;
        (set.size() > 0).then(|| set.clone())
    });
    let point = tiles.map(|set| set.random_point(&mut draw)).unwrap_or_default();
    crate::astar::hull::EeHullPoint::new(point.x, point.y)
}

/// Resolve the map and area together. Only a failed first pick needs the
/// whole point list, in reverse BuildPointList order for the shuffle.
pub(super) fn rect_candidates(world: &crate::World, area: u64, first: crate::astar::hull::EeHullPoint) -> Vec<EePoint> {
    let mut points = Vec::new();
    let Some(map) = world.map() else { return points };
    if map.tile(i64::from(first.x), i64::from(first.y)).is_some() {
        return points;
    }
    if let Some(record) = crate::astar::objects::area_ref_in(world.areas(), world.towns(), area) {
        record.tiles.set.points(crate::astar::sparse::PointList::All(1), &mut points);
        points.retain(|p| map.tile(i64::from(p.x), i64::from(p.y)).is_some());
        points.reverse();
    }
    points
}

/// Shuffle eligible tiles only after releasing the map borrow.
pub(super) fn rect_on_map_point(mut tiles: Vec<EePoint>, random: impl FnMut(i32, i32) -> i32) -> Option<EePoint> {
    crate::units::uu_direct::ai_random_shuffle(&mut tiles, random);
    tiles.first().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> EeAStarCmRecord {
        EeAStarCmRecord::new()
    }

    #[test]
    fn the_rectangles_point_is_a_shuffled_on_map_tile() {
        let p = |x, y| EePoint { x, y };
        let mut world = crate::World::new();
        let mut map = Box::new(crate::world::Map::new(1.0));
        map.rts.mSize = 5;
        map.rts.mU19561C = 5;
        map.reserve_tiles(25);
        map.reset_grid(25);
        for x in [1, 2, 4] {
            let (idx, _) = map.take_next_tile(0.0).unwrap();
            map.set_grid_slot(x, 1, Some(idx));
        }
        world.install_map(map);
        let (_, h) = world.towns_mut().alloc_town(0);
        world.towns_mut().get_mut(h).unwrap().area.tiles.set.create(&[p(1, 1), p(2, 1), p(3, 1), p(4, 1)]);
        let candidates = rect_candidates(&world, h, crate::astar::hull::EeHullPoint::new(3, 1));
        assert_eq!(candidates, [p(1, 1), p(2, 1), p(4, 1)]);
        // the on-map tiles from the back: (1,1), (2,1), (4,1); draws (0, 1) -> 0, (0, 2) -> 2
        let mut draws = vec![];
        let got = rect_on_map_point(candidates, |a, b| {
            draws.push((a, b));
            if b == 2 {
                2
            } else {
                0
            }
        });
        assert_eq!(draws, vec![(0, 1), (0, 2)]);
        // [(1,1),(2,1),(4,1)] -> swap(1,0) -> [(2,1),(1,1),(4,1)] -> swap(2,2) -> first (2,1)
        assert_eq!(got, Some(p(2, 1)));
        let first = crate::astar::hull::EeHullPoint::new(1, 1);
        let none = rect_candidates(&world, h, first);
        assert_eq!(rect_on_map_point(none, |_, _| panic!("no shuffle on a valid first tile")), None);
    }

    #[test]
    fn random_draw_can_reenter_and_free_the_source_area() {
        let h = crate::astar::objects::new_object(EeAStarCmTable::RectangleAreas);
        crate::astar::objects::with_area(h, |_, tiles| tiles.set.create(&[EePoint { x: 2, y: 7 }]));
        let mut draws = 0;
        let picked = area_random_point(h, || {
            draws += 1;
            if draws == 1 {
                crate::astar::objects::free_object(h);
            }
            0.5
        });
        assert_eq!((picked.x, picked.y), (2, 7));
        assert!(draws > 0);
        let missing = area_random_point(h, || panic!("no draws after release"));
        assert_eq!((missing.x, missing.y), (0, 0));
    }

    #[test]
    fn lookups_of_an_empty_manager_are_none() {
        let r = record();
        assert_eq!(r.continent_id_at(3, 4), 0);
        assert_eq!(r.continent_at(-1, 4), 0);
        assert_eq!(r.sector_at(0, 0), 0);
        assert_eq!(r.sub_sector_id_at(0, 0), 0);
        assert_eq!(r.sub_sector_at(0, 0), 0);
    }

    #[test]
    fn ids_of_a_table_entry() {
        let mut r = record();
        r.tables_mut().tables[EeAStarCmTable::Continents as usize].resize(3, 0);
        r.tables_mut().tables[EeAStarCmTable::Continents as usize][2] = 0x50;
        assert_eq!(r.continent_of_id(2), 0x50);
        assert_eq!(r.continent_of_id(0), 0);
        assert_eq!(r.continent_of_id(7), 0);
        assert_eq!(r.sub_sector_of_id(0), 0);
    }
}
