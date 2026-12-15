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
use crate::astar::cm_query;
use crate::astar::continent::EeAStarContinentList;
use crate::astar::continent_grid::EePoint;
use crate::astar::hull::EeHullPoint;
use crate::astar::objects;
use crate::astar::repair::{self, EeAreaTile, NEIGHBOURS};

const TILE_FOREST: i32 = 4;
const TILE_WATER: i32 = 2;
const TILE_MAP_EDGE: i32 = 6;
const TILE_UNIT_OBSTACLE: i32 = 0xc;
const TERRAIN_DEEP_WATER: i64 = 1;
const TERRAIN_SHALLOW_WATER: i64 = 10;
const TERRAIN_SPACE: i64 = 12;

fn set_table(r: &mut EeAStarCmRecord, t: EeAStarCmTable, index: usize, h: u64) {
    if let Some(slot) = r.tables_mut().tables[t as usize].get_mut(index) {
        *slot = h;
    }
}

fn first_path_area_containing_in(world: &crate::World, r: &EeAStarCmRecord, ids: &[u16], p: EePoint) -> u64 {
    for &id in ids.iter().rev() {
        let h = r.table_at(EeAStarCmTable::PathAreas, id as usize);
        if h != 0 && crate::astar::cm_host::contains_in(world, h, p) {
            return h;
        }
    }
    0
}

fn path_area_at_in(world: &crate::World, r: &EeAStarCmRecord, p: EePoint) -> u64 {
    if !crate::astar::cm_host::has_tile_in(world, p) {
        return 0;
    }
    let sub = match r.sub_sector_id_at_in(world, p) {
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
        match r.sector_index(p.x, p.y).map(|i| r.table_at(EeAStarCmTable::PathSectors, i)) {
            Some(s) if s != 0 => world
                .areas()
                .sector(s)
                .map_or(0, |sec| first_path_area_containing_in(world, r, &sec.lists.path_area_ids, p)),
            _ => 0,
        }
    } else {
        match r.continent_at_in(world, p) {
            0 => 0,
            c => world.areas().continent(c).and_then(|co| co.rec.lists()).map_or(0, |l| {
                let ids: Vec<u16> = l.ids(EeAStarContinentList::PathAreas).iter().map(|&v| v as u16).collect();
                first_path_area_containing_in(world, r, &ids, p)
            }),
        }
    }
}

/// `EEAIAreaTileAt` in `world`: the tile as `repair` reads it, and its path area.
fn area_tile_in(world: &crate::World, r: &EeAStarCmRecord, p: EePoint) -> (EeAreaTile, u64) {
    let terrain = crate::astar::cm_host::terrain_in(world, p);
    let mut t = EeAreaTile { tile: terrain >= 0, ..Default::default() };
    let mut a = 0;
    if t.tile {
        t.terrain = terrain as i32;
        a = path_area_at_in(world, r, p);
    }
    t.area = a != 0;
    if a != 0 {
        let size = objects::area_ref_in(world.areas(), world.towns(), a).map_or(0, |ar| ar.tiles.set.size() as i32);
        if let Some(pa) = world.areas().path_area(a) {
            let p = &pa.rec;
            t.id = p.id;
            t.continent = p.continent_id;
            t.kind = p.kind as i32;
            t.unit_id = p.unit_id as i32;
            t.size = size;
            t.land_mass = p.land_mass;
            t.water_body = p.water_body;
            t.space_region = p.space_region;
            t.surface_region = p.surface_region;
        }
    }
    (t, a)
}

/// `EEAIAreaNeighbours` in `world`: the eight neighbours in the C++'s order and their areas.
fn neighbours_in(world: &crate::World, r: &EeAStarCmRecord, p: EePoint) -> ([EeAreaTile; 8], [u64; 8]) {
    let mut tiles = [EeAreaTile::default(); 8];
    let mut areas = [0u64; 8];
    for (k, (dx, dy)) in NEIGHBOURS.iter().enumerate() {
        let (t, a) = area_tile_in(world, r, EePoint { x: p.x + *dx as i32, y: p.y + *dy as i32 });
        tiles[k] = t;
        areas[k] = a;
    }
    (tiles, areas)
}

fn adjacent_area_id_in(world: &crate::World, r: &EeAStarCmRecord, region_and_area: (i32, i32), p: EePoint) -> u16 {
    if crate::astar::cm_host::map_size_in(world) < 0 {
        return 0;
    }
    let (centre, _) = area_tile_in(world, r, p);
    let (around, _) = neighbours_in(world, r, p);
    repair::adjacent_area_id(region_and_area.0, region_and_area.1, &centre, &around)
}

/// `GetAdjacentAreaID(kind, tile, area kind)`: the tile and its neighbours read again, then `repair`'s choice.
pub fn adjacent_area_id(r: &EeAStarCmRecord, kind: i32, x: i32, y: i32, area_kind: i32) -> u16 {
    crate::astar::world_view::read_world(|world| adjacent_area_id_in(world, r, (kind, area_kind), EePoint { x, y }))
}

fn points_of_in(world: &crate::World, h: u64, out: &mut Vec<EeHullPoint>) {
    let mut list = Vec::new();
    if let Some(area) = objects::area_ref_in(world.areas(), world.towns(), h) {
        area.tiles.set.points(ee_base::sparse::set::PointList::All(1), &mut list);
    }
    out.clear();
    out.extend(list.iter().map(|p| EeHullPoint { x: p.x as i32, y: p.y as i32 }));
}

fn create(session: super::cm_passes::RegionOwner<'_>, h: u64, tiles: &[EeHullPoint]) {
    crate::astar::cm_host::area_create_tiles_in(session.0, h, tiles);
}

/// The area goes: its continent's and sectors' lists, the sub sectors that named it take `new_id`, the serial table,
/// the table (its id freed), the object.
fn drop_area(
    session: super::cm_passes::RegionOwner<'_>,
    r: &mut EeAStarCmRecord,
    old: u64,
    new_id: u16,
    sector_ids: &[u16],
    from_sector_table_index: bool,
) {
    session.update(|world| {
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
pub(super) fn repair_path_area(session: super::cm_passes::RegionOwner<'_>, r: &mut EeAStarCmRecord, x: i32, y: i32) {
    let pt = EePoint { x, y };
    let (sub, area, terrain, kind, continent, current) = session.inspect(|w| {
        let sub = match r.sub_sector_id_at_in(w, pt) {
            0 => 0,
            id => r.table_at(EeAStarCmTable::PathSubSectors, id as usize),
        };
        let area = path_area_at_in(w, r, pt);
        (
            sub,
            area,
            crate::astar::cm_host::terrain_in(w, pt),
            crate::astar::cm_host::tile_kind_in(w, r, pt),
            r.continent_id_at_in(w, pt),
            w.areas().path_area(area).map(|p| (p.rec.kind, p.rec.continent_id)),
        )
    });
    let Some((area_kind, area_continent_id)) = current else {
        return;
    };
    if area_kind == kind {
        return;
    }
    if sub != 0 {
        session.update(|w| {
            if let Some(s) = w.areas_mut().sub_mut(sub) {
                s.rec.is_stale = true;
            }
        });
    }
    let mut merged: Vec<u64> = Vec::new();
    let mut tiles: Vec<EeHullPoint> = Vec::new();
    let mut other: Vec<EeHullPoint> = Vec::new();
    let mut new_id: u16 = 0;
    let tile = EeHullPoint { x, y };
    if terrain >= 0 {
        let ((around, areas), wall) = session.inspect(|w| {
            let wall = if kind == TILE_UNIT_OBSTACLE { crate::astar::cm_host::wall_id_in(w, pt) } else { -1 };
            (neighbours_in(w, r, pt), wall)
        });
        let plan = repair::repair_plan(kind, area_continent_id, continent, wall, &around);
        if plan.action == repair::REPAIR_JOIN {
            let best = areas[plan.target as usize];
            session.update(|w| {
                points_of_in(w, best, &mut tiles);
                if let Some(id) = w.areas().id_of(best) {
                    if let Some(pa) = w.areas_mut().path_area_mut(id) {
                        pa.base.tiles.set.insert(EePoint { x: x as i32, y: y as i32 });
                    }
                }
            });
            tiles.push(tile);
            for k in 0..plan.merged_count as usize {
                let o = areas[plan.merged[k] as usize];
                merged.push(o);
                session.inspect(|w| points_of_in(w, o, &mut other));
                tiles.extend_from_slice(&other);
            }
            create(session, best, &tiles);
            new_id = session.inspect(|w| w.areas().path_area(best).map_or(0, |p| p.rec.id));
        } else if plan.action == repair::REPAIR_SINGLE {
            let single = areas[plan.target as usize];
            session.inspect(|w| points_of_in(w, single, &mut tiles));
            tiles.push(tile);
            create(session, single, &tiles);
            new_id = session.inspect(|w| w.areas().path_area(single).map_or(0, |p| p.rec.id));
        } else {
            let mut path = Box::<objects::EeAStarPathAreaObj>::default();
            let id = r.new_path_area_id();
            r.last_serial = r.last_serial.wrapping_add(1);
            let serial = r.last_serial;
            path.base.area.serial = serial;
            let single = objects::publish(session, objects::AreaPayload::PathArea(path));
            let wall =
                (kind == TILE_UNIT_OBSTACLE).then(|| session.inspect(|w| crate::astar::cm_host::wall_id_in(w, pt)));
            let region = |r: &mut EeAStarCmRecord, which: i32| -> u16 {
                let found = session.inspect(|w| adjacent_area_id_in(w, r, (which as i32, kind), pt));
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
            let continent_id = session.inspect(|w| r.continent_id_at_in(w, pt));
            session.update(|w| {
                let Some(key) = w.areas().id_of(single) else { return };
                let Some(pa) = w.areas_mut().path_area_mut(key) else { return };
                let p = &mut pa.rec;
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
            tiles.push(tile);
            create(session, single, &tiles);
            let areas_table = &mut r.tables_mut().tables[EeAStarCmTable::PathAreas as usize];
            if id as usize >= areas_table.len() {
                areas_table.push(single);
            } else {
                areas_table[id as usize] = single;
            }
            new_id = id;
            r.tables_mut().add_area(serial, single);
            let c = session.inspect(|w| r.continent_at_in(w, pt));
            if c != 0 {
                session.update(|w| {
                    if let Some(cont) = w.areas_mut().continent_mut(c) {
                        cont.rec.lists_mut().add_id(EeAStarContinentList::PathAreas, id);
                    }
                });
            }
        }
    }
    // the merged areas hand their sectors and sub sectors to the new id
    let mut sector_ids: Vec<u16> = Vec::new();
    for &old in merged.iter().rev() {
        let ids =
            session.inspect(|w| w.areas().path_area(old).map(|p| p.rec.sector_ids().to_vec()).unwrap_or_default());
        sector_ids.extend_from_slice(&ids);
        drop_area(session, r, old, new_id, &ids, true);
    }
    // the tile leaves its old area; an emptied area goes
    let empty_ids = session.update(|w| {
        crate::astar::cm_host::remove_tile_in(w, area, EeHullPoint::new(x, y));
        let empty = objects::area_ref_in(w.areas(), w.towns(), area).map_or(0, |ar| ar.tiles.set.size()) == 0;
        empty.then(|| w.areas().path_area(area).map(|p| p.rec.sector_ids().to_vec()).unwrap_or_default())
    });
    if let Some(ids) = empty_ids {
        drop_area(session, r, area, new_id, &ids, false);
    }
    // the new area joins the tile's sector and the merged areas' sectors
    let new_area = r.table_at(EeAStarCmTable::PathAreas, new_id as usize);
    if new_area == 0 {
        return;
    }
    let join = |r: &mut EeAStarCmRecord, s: u64| {
        session.update(|w| {
            let Some(sid) = w.areas_mut().sector_mut(s).map(|sec| {
                sec.lists.add_path_area_id(new_id);
                sec.id
            }) else {
                return;
            };
            if let Some(key) = w.areas().id_of(new_area) {
                if let Some(pa) = w.areas_mut().path_area_mut(key) {
                    pa.rec.add_sector_id(sid);
                }
            }
        });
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
        repair_path_area(crate::astar::cm_passes::RegionOwner(&crate::astar::cm_passes::Fixture), r, 3, 4);
        assert_eq!(r.last_serial, 0);
        assert_eq!(adjacent_area_id(r, 1, 3, 4, 2), 0);
    }

    #[test]
    fn repair_path_area_isolates_two_worlds_with_identical_area_handles() {
        use crate::astar::cm_passes::RegionOwner;
        use crate::world::game_hooks::GameWorld;

        struct Owner(std::sync::Mutex<crate::World>);
        impl GameWorld for Owner {
            fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
                f(&self.0.try_lock().expect("no nested cm_repair borrow"));
            }
            fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
                f(&mut self.0.try_lock().expect("no nested cm_repair borrow"));
            }
        }

        const CONTINENT: u64 = 0x5100;
        const AREA_INITIAL: u64 = 0x5200;
        const SUB_SECTOR: u64 = 0x5300;
        const TOWN: u64 = 0x7100;

        let setup = |town_id: i32| {
            let cell = Owner(std::sync::Mutex::new(crate::World::new()));
            let owner: &dyn GameWorld = &cell;
            let mut r = EeAStarCmRecord::new();
            r.width = 2;
            r.height = 1;
            r.continent_ids = Some(vec![1, 1].into());
            r.sub_sector_ids = Some(vec![1, 1].into());
            r.tables_mut().tables[EeAStarCmTable::Continents as usize] = vec![0, CONTINENT];
            r.tables_mut().tables[EeAStarCmTable::PathAreas as usize] = vec![0, AREA_INITIAL];
            r.tables_mut().tables[EeAStarCmTable::PathSubSectors as usize] = vec![0, SUB_SECTOR];

            owner.update(|w| {
                let mut map = Box::new(crate::world::Map::new(1.0));
                map.rts.mSize = 2;
                map.reserve_tiles(2);
                map.reset_grid(4);
                for x in 0..2 {
                    let (idx, _) = map.take_next_tile(0.0).unwrap();
                    map.set_grid_slot(x, 0, Some(idx));
                    map.tile_mut(x as i64, 0).unwrap().set_terrain_type(0);
                }
                w.install_map(map);

                let mut cont = Box::<objects::EeAStarContinentObj>::default();
                cont.rec.id = 1;
                cont.rec.category = 1;
                cont.rec.lists_mut().add_id(EeAStarContinentList::PathAreas, 1);
                cont.base.tiles.set.create(&[EePoint { x: 0, y: 0 }, EePoint { x: 1, y: 0 }]);
                w.areas_mut().insert_payload_for_test(CONTINENT, objects::AreaPayload::Continent(cont));

                let mut pa = Box::<objects::EeAStarPathAreaObj>::default();
                pa.rec.id = 1;
                pa.rec.continent_id = 1;
                pa.rec.kind = 1; // land
                pa.rec.land_mass = 1;
                pa.rec.surface_region = 1;
                pa.base.area.serial = 10;
                pa.base.tiles.set.create(&[EePoint { x: 0, y: 0 }, EePoint { x: 1, y: 0 }]);
                w.areas_mut().insert_payload_for_test(AREA_INITIAL, objects::AreaPayload::PathArea(pa));

                let mut sub = Box::<objects::EeAStarSubSectorObj>::default();
                sub.rec.id = 1;
                sub.rec.path_area_id = 1;
                sub.rec.is_stale = false;
                w.areas_mut().insert_payload_for_test(SUB_SECTOR, objects::AreaPayload::SubSector(sub));

                w.towns_mut().insert_town_for_test(TOWN, 0);
                objects::with_town_fields_mut_in(w, TOWN, |t| t.mTownID = town_id).unwrap();
            });
            r.last_serial = 10;
            r.next_path_area_id = 2;
            r.next_land_mass = 2;
            r.next_surface_region = 2;
            (cell, r)
        };

        let (first, mut r_first) = setup(11);
        let (second, r_second) = setup(22);
        let owner_first: &dyn GameWorld = &first;
        let owner_second: &dyn GameWorld = &second;

        // Flip tile (0, 0) in `first` only (shallow water on a land continent -> kind change) and repair.
        owner_first.update(|w| {
            w.map_mut().unwrap().tile_mut(0, 0).unwrap().set_terrain_type(TERRAIN_SHALLOW_WATER as i32);
            objects::with_town_fields_mut_in(w, TOWN, |t| t.mValue = 500).unwrap();
        });
        repair_path_area(RegionOwner(owner_first), &mut r_first, 0, 0);

        // `first` split off a new path area for (0, 0), marked subsector stale, and left (1, 0) in AREA_INITIAL.
        assert_eq!(r_first.last_serial, 11);
        let new_handle = r_first.table_at(EeAStarCmTable::PathAreas, 2);
        assert_ne!(new_handle, 0);
        assert_eq!(
            owner_first.inspect(|w| (
                w.areas().sub(SUB_SECTOR).unwrap().is_stale,
                objects::area_ref_in(w.areas(), w.towns(), AREA_INITIAL).unwrap().tiles.set.size(),
                objects::area_ref_in(w.areas(), w.towns(), new_handle).unwrap().tiles.set.size(),
                w.towns().get(TOWN).unwrap().town.mTownID,
                w.towns().get(TOWN).unwrap().town.mValue,
            )),
            (true, 1, 1, 11, 500)
        );

        // `second` sharing the exact same handles is completely untouched.
        assert_eq!(r_second.last_serial, 10);
        assert_eq!(
            owner_second.inspect(|w| (
                w.areas().sub(SUB_SECTOR).unwrap().is_stale,
                objects::area_ref_in(w.areas(), w.towns(), AREA_INITIAL).unwrap().tiles.set.size(),
                w.towns().get(TOWN).unwrap().town.mTownID,
                w.towns().get(TOWN).unwrap().town.mValue,
            )),
            (false, 2, 22, 0)
        );
    }
}
