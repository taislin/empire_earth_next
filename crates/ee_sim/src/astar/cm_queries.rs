//! The continent manager's queries and changes as its callers make them (was EEAIContinentManager.cpp): each one
//! its CNTQ record (cm_capture.rs) around the record's lookups (cm_query.rs, cm_io.rs, cm_repair.rs). The C++
//! class's members are inline forwarders to these (ee/EEAIContinentManager.h); a unit is passed as its handle and
//! read through the world's views (its id, its tile).

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::astar::cm::{EeAStarCmRecord, EeAStarCmTable};
use crate::astar::cm_capture::{self as cap, Query};
use crate::astar::cm_query;
use crate::astar::continent_grid::EePoint;
use crate::astar::hull::EeHullPoint;
use crate::astar::manager;
use crate::astar::objects;

/// A unit's id (-1 for none) and tile (`mTileX`, `mTileY`) read from `w` by typed [`crate::ids::UnitId`].
fn unit_facts_id_in(w: &crate::World, id: crate::ids::UnitId) -> (i64, i32, i32) {
    w.units().get(id).map_or((-1, 0, 0), |u| (i64::from(u.rts.mUnitID), u.rts.mTileX, u.rts.mTileY))
}

/// A unit's id (-1 for none) and tile (`mTileX`, `mTileY`) read from `w`.
pub(crate) fn unit_facts_in(w: &crate::World, unit: u64) -> (i64, i32, i32) {
    crate::astar::world_view::unit_id_in(w, unit).map_or((-1, 0, 0), |id| unit_facts_id_in(w, id))
}

fn unit_facts(unit: u64) -> (i64, i32, i32) {
    crate::astar::world_view::read_world(|w| unit_facts_in(w, unit))
}

/// A unit's tile (`mTileX`, `mTileY`), for the manager's lookups by a unit.
pub fn unit_tile(unit: u64) -> EeHullPoint {
    let (_, x, y) = unit_facts(unit);
    EeHullPoint::new(x, y)
}

/// Which area a tile or unit lookup asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmArea {
    /// `GetChokePointAt`
    ChokePoint,
    /// `GetForestAt`
    Forest,
    /// `GetHillAt`
    Hill,
    /// `GetPathAreaAt`
    PathArea,
}

fn pairs(p: &[EeHullPoint]) -> Vec<(i32, i32)> {
    p.iter().map(|t| (t.x, t.y)).collect()
}

/// `GetConnectedIDs` (`with_self`) / `GetAdjacentIDs`: the continents adjacent to `id`.
pub fn adjacent_ids(r: &EeAStarCmRecord, id: u16, with_self: bool) -> Vec<u16> {
    let q = Query::new(r, if with_self { cap::Kind::ConnectedIds } else { cap::Kind::AdjacentIds });
    q.i(id as i64);
    let ids = if (id as i32) < r.flags_width { r.adjacent_ids(id, with_self) } else { Vec::new() };
    q.shorts(&ids);
    ids
}

/// `HasShoreTile(tiles)`.
pub fn has_shore_tile(r: &EeAStarCmRecord, tiles: &[EeHullPoint]) -> bool {
    let q = Query::new(r, cap::Kind::HasShoreTile);
    q.points(&pairs(tiles));
    let result = tiles.iter().any(|&t| r.tables().is_shore(t));
    q.i(result as i64);
    result
}

/// `InSameContinent(first, second)`: the two units' tiles have one continent id.
pub fn in_same_continent(r: &EeAStarCmRecord, first: u64, second: u64) -> bool {
    let q = Query::new(r, cap::Kind::InSameContinent);
    let ((a, ax, ay), (b, bx, by)) =
        crate::astar::world_view::read_world(|w| (unit_facts_in(w, first), unit_facts_in(w, second)));
    q.i(a);
    q.i(b);
    let result = r.continent_id_at(ax, ay) == r.continent_id_at(bx, by);
    q.i(result as i64);
    result
}

/// `InSameArea(tiles, kind)`.
pub fn in_same_area(r: &EeAStarCmRecord, tiles: &[EeHullPoint], kind: i32) -> bool {
    let q = Query::new(r, cap::Kind::InSameArea);
    q.points(&pairs(tiles));
    q.i(kind as i64);
    let result = cm_query::in_same_area(r, tiles, kind);
    q.i(result as i64);
    result
}

/// `GetChokePoints(out, id, clear)`: continent `id`'s choke points (every one for 0) appended to `out`.
pub fn choke_points(r: &EeAStarCmRecord, id: u16, clear: bool, out: &mut Vec<u64>) {
    if clear {
        out.clear();
    }
    let q = Query::new(r, cap::Kind::ChokePoints);
    q.i(id as i64);
    q.i(clear as i64);
    q.i(out.len() as i64);
    for h in cm_query::choke_points(r, id) {
        out.push(h);
    }
    q.areas(out);
}

/// `AreConnected(first, second, flags)`.
pub fn are_connected(first: u64, second: u64, flags: i32) -> bool {
    crate::astar::world_view::read_world(|world| {
        let q = Query::in_world(world, cap::Kind::Connected);
        q.area_in(world, first);
        q.area_in(world, second);
        q.i(flags as i64);
        let result = cm_query::are_connected(world.areas(), first, second, flags);
        q.i(result as i64);
        result
    })
}

/// `GetPathSubSectorAt(unit)`: the sub sector at the unit's tile (0 if none).
pub fn sub_sector_at(r: &EeAStarCmRecord, unit: u64) -> u64 {
    let q = Query::new(r, cap::Kind::SubSectorAt);
    let (id, h, sub_id) = crate::astar::world_view::read_world(|world| {
        let (id, x, y) = unit_facts_in(world, unit);
        let sid = r.sub_sector_id_at_in(world, EePoint { x, y });
        let h = if sid == 0 {
            0
        } else {
            r.tables().tables[EeAStarCmTable::PathSubSectors as usize].get(sid as usize).copied().unwrap_or(0)
        };
        let sub_id = if h == 0 { -1 } else { world.areas().sub(h).map_or(-1, |s| i64::from(s.id)) };
        (id, h, sub_id)
    });
    q.i(id);
    q.i(sub_id);
    h
}

/// `GetTilesNextTo(x, y, out, id)` without a CNTQ scope (its CNTN record): whether tile (x, y) is on continent
/// `id` or on an adjacent one with a neighbour tile on `id`; `out` gets those neighbours.
pub fn tiles_next_to(r: &EeAStarCmRecord, x: i32, y: i32, id: u16, out: &mut Vec<EePoint>) -> bool {
    // the matrix's flags_width x flags_width entries
    let flags: &[bool] = r.tile_flags.as_deref().map_or(&[], |g| {
        let n = (r.flags_width * r.flags_width) as usize;
        g.get(..n).unwrap_or(g)
    });
    let result = manager::tiles_next_to(
        x as i32,
        y as i32,
        id,
        r.width as u32,
        r.height as u32,
        flags,
        r.flags_width as i32,
        &mut |tx, ty| r.continent_id_at(tx as i32, ty as i32),
        out,
    );
    let tiles: Vec<(i32, i32)> = out.iter().map(|p| (p.x as i32, p.y as i32)).collect();
    cap::next_to(r, x, y, id, result, &tiles);
    result
}

/// `IsNextToArea(x, y, id)`.
pub fn is_next_to_area(r: &EeAStarCmRecord, x: i32, y: i32, id: u16) -> bool {
    let q = Query::new(r, cap::Kind::NextToArea);
    q.i(x as i64);
    q.i(y as i64);
    q.i(id as i64);
    let mut tiles = Vec::new();
    let result = tiles_next_to(r, x, y, id, &mut tiles);
    q.i(result as i64);
    result
}

/// `RepairPathArea(tile)`.
pub(super) fn repair_path_area(session: super::cm_passes::RegionOwner<'_>, r: &mut EeAStarCmRecord, x: i32, y: i32) {
    let q = Query::new(r, cap::Kind::RepairPathArea);
    q.tile(x as i64, y as i64);
    crate::astar::cm_repair::repair_path_area(session, r, x, y);
    q.state(r);
}

/// `RemoveForestTile(unit)`: once no wood with resources is left on the unit's tile, the tile leaves its forest.
pub fn remove_forest_tile(r: &mut EeAStarCmRecord, unit: u64) {
    let q = Query::new(r, cap::Kind::RemoveForestTile);
    let (id, x, y, empty) = crate::astar::world_view::read_world(|world| {
        let (id, x, y) = unit_facts_in(world, unit);
        let tile = crate::world::MapView::from_world(world).and_then(|m| m.tile(i64::from(x), i64::from(y)));
        let remaining = tile.is_some_and(|tl| {
            crate::astar::world_view::tile_resource_kind_in(world, Some(tl)) != 0
                && tl.units_in(world).flatten().any(|u| {
                    u.class_in(world).is_some_and(|c| i64::from(c.unit_class().fields.mResourceType) == RESOURCE_WOOD)
                        && u.resource_amount() > 0
                })
        });
        (id, x, y, !remaining)
    });
    q.i(id);
    if unit != 0 {
        q.tile(x as i64, y as i64);
    }
    cm_query::remove_forest_tile(r, x, y, empty);
    q.state(r);
}

const RESOURCE_WOOD: i64 = 3;

/// `RemoveSectorTiles(sector)`: its pending tiles dropped using the owning `areas` table.
pub fn remove_sector_tiles_in(areas: &objects::AreaTable, r: &mut EeAStarCmRecord, sector: u64) {
    if let Some(id) = areas.sector(sector).map(|s| s.id) {
        r.tables_mut().remove_sector_tiles(id);
    }
}

/// `RemoveSectorTiles(sector)`: its pending tiles dropped.
pub fn remove_sector_tiles_of(r: &mut EeAStarCmRecord, sector: u64) {
    crate::astar::world_view::read_world(|world| remove_sector_tiles_in(world.areas(), r, sector));
}

impl EeAStarCmRecord {
    /// The area lookups by a tile in `world` (`GetChokePointAt`, `GetForestAt`, `GetHillAt`, `GetPathAreaAt`),
    /// with their CNTQ records: the area's handle, 0 for none.
    pub fn area_at_in(&self, world: &crate::World, area: CmArea, pt: EePoint) -> u64 {
        let q = Query::new(
            self,
            match area {
                CmArea::ChokePoint => cap::Kind::ChokePointAt,
                CmArea::Forest => cap::Kind::ForestAt,
                CmArea::Hill => cap::Kind::HillAt,
                CmArea::PathArea => cap::Kind::PathAreaAt,
            },
        );
        q.tile(pt.x as i64, pt.y as i64);
        let result = match area {
            CmArea::ChokePoint => cm_query::choke_point_at_in(world, self, pt),
            CmArea::Forest => cm_query::forest_at_in(world, self, pt),
            CmArea::Hill => cm_query::hill_at_in(world, self, pt),
            CmArea::PathArea => cm_query::path_area_at_in(world, self, pt),
        };
        q.area_in(world, result);
        result
    }

    /// The area lookups by a tile (`GetChokePointAt`, `GetForestAt`, `GetHillAt`, `GetPathAreaAt`), with their
    /// CNTQ records: the area's handle, 0 for none.
    pub fn area_at(&self, kind: CmArea, x: i32, y: i32) -> u64 {
        crate::astar::world_view::read_world(|world| self.area_at_in(world, kind, EePoint { x, y }))
    }

    /// `GetContinentCenter(id)`: its hull's center, (0, 0) for an unknown id.
    pub fn continent_center_in(&self, world: &crate::World, id: u16) -> EeHullPoint {
        let q = Query::new(self, cap::Kind::ContinentCenter);
        q.i(id as i64);
        let p = match self.table_at(EeAStarCmTable::Continents, id as usize) {
            0 => EeHullPoint::default(),
            c => objects::area_ref_in(world.areas(), world.towns(), c).map_or_default(|a| a.area.hull_center),
        };
        q.tile(p.x as i64, p.y as i64);
        p
    }

    /// `GetContinentCenter(id)`: its hull's center, (0, 0) for an unknown id.
    pub fn continent_center(&self, id: u16) -> EeHullPoint {
        crate::astar::world_view::read_world(|world| self.continent_center_in(world, id))
    }

    /// `GetContinentTiles(id, out)`: continent `id`'s tiles (the caller's list is rebuilt from them), none for an
    /// unknown id (`before`, the caller's list, is then kept: the capture notes it).
    pub fn continent_tiles_in(&self, world: &crate::World, id: u16, before: &[EeHullPoint]) -> Option<Vec<EePoint>> {
        let q = Query::new(self, cap::Kind::ContinentTiles);
        q.i(id as i64);
        q.i(before.len() as i64);
        let c = self.table_at(EeAStarCmTable::Continents, id as usize);
        if c == 0 {
            q.points(&pairs(before));
            return None;
        }
        let mut points = Vec::new();
        if let Some(area) = objects::area_ref_in(world.areas(), world.towns(), c) {
            area.tiles.set.points(crate::astar::sparse::PointList::All(1), &mut points);
        }
        q.points(&points.iter().map(|p| (p.x as i32, p.y as i32)).collect::<Vec<_>>());
        Some(points)
    }

    /// `GetContinentTiles(id, out)`: continent `id`'s tiles (the caller's list is rebuilt from them), none for an
    /// unknown id (`before`, the caller's list, is then kept: the capture notes it).
    pub fn continent_tiles(&self, id: u16, before: &[EeHullPoint]) -> Option<Vec<EePoint>> {
        crate::astar::world_view::read_world(|world| self.continent_tiles_in(world, id, before))
    }

    /// `GetLargestContinent(kind)`.
    pub fn largest_continent(&self, kind: i32) -> i32 {
        let q = Query::new(self, cap::Kind::LargestContinent);
        q.i(kind as i64);
        let result = cm_query::largest_continent(self, kind as i8) as i32;
        q.i(result as i64);
        result
    }

    /// `GetContinent(tile, region)` in `world`: the region id of the tile's path area.
    pub fn region_id_in(&self, world: &crate::World, pt: EePoint, region: i32) -> u16 {
        let q = Query::new(self, cap::Kind::Continent);
        q.tile(pt.x as i64, pt.y as i64);
        q.i(region as i64);
        let result = cm_query::region_id_at_in(world, self, pt, region);
        q.i(result as i64);
        result
    }

    /// `GetContinent(tile, kind)`: the kind's region id of the tile's path area.
    pub fn region_id(&self, x: i32, y: i32, kind: i32) -> u16 {
        crate::astar::world_view::read_world(|world| self.region_id_in(world, EePoint { x, y }, kind))
    }

    /// `GetRandomArea(kind, random, continent)`.
    pub fn random_area(&self, kind: i32, continent: u16, random: &ee_base::random::RandomStream) -> u64 {
        let q = Query::new(self, cap::Kind::RandomArea);
        q.i(kind as i64);
        q.i(continent as i64);
        let result = cm_query::random_area(self, kind, continent, random);
        q.area(result);
        result
    }

    /// `GetRandomContinent(kind, random)`.
    pub fn random_continent(&self, kind: i32, random: &ee_base::random::RandomStream) -> u64 {
        let q = Query::new(self, cap::Kind::RandomContinent);
        q.i(kind as i64);
        let result = cm_query::random_continent(self, kind as u8, random);
        q.area(result);
        result
    }

    /// `AddArea(area)`: the serial table gets the area under its serial.
    pub fn add_area_handle_in(&mut self, world: &crate::World, area: u64) {
        if let Some(serial) = objects::area_ref_in(world.areas(), world.towns(), area).map(|a| a.area.serial) {
            self.tables_mut().add_area(serial, area);
        }
    }

    /// `AddArea(area)`: the serial table gets the area under its serial.
    pub fn add_area_handle(&mut self, area: u64) {
        crate::astar::world_view::read_world(|world| self.add_area_handle_in(world, area));
    }

    /// `AddArea(area)`: the serial table gets the area under its serial.
    pub fn add_object_area(&mut self, area: u64) {
        self.add_area_handle(area);
    }

    /// `RemoveArea(area)`: its serial leaves the table; whether it was there.
    pub fn remove_object_area_in(&mut self, world: &crate::World, area: u64) -> bool {
        objects::area_ref_in(world.areas(), world.towns(), area)
            .is_some_and(|a| self.tables_mut().remove_area(a.area.serial))
    }

    /// `RemoveArea(area)`: its serial leaves the table; whether it was there.
    pub fn remove_object_area(&mut self, area: u64) -> bool {
        crate::astar::world_view::read_world(|world| self.remove_object_area_in(world, area))
    }
}
