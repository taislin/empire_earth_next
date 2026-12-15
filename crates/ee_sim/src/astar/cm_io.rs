//! The continent manager's whole state as bytes, from the records (`cm`, `area`, `continent`, `area_kinds`,
//! `sector_rec`): the saved game's block (save 0.263, EEAIContinentSave.cpp's format: `WriteRegions` /
//! `ReadRegions`, byte for byte), its digest (`EEContinentRegionsDigest`), and the CNTR capture record with its
//! FNV-1a 64 (`EEAIContinentFill`, `EEAIContinentDigest`, TEST ONLY). The tile lookups they need
//! (`GetContinentID`, `GetPathSubSectorID` with their searches through the sectors once a grid is freed) are here too.
//!
//! Area containment emits HULL captures during point lookup.
//!
//! RUST_PLAN 2.1: the C++'s orders (tables by index, lists as stored, the sub sectors numbered as the writer met
//! them), its widths (`U16` written as 4 bytes, a flag as 1), and its bounds checks on a damaged block.

// `c_long`/`c_ulong` are 32 bits on Windows, 64 on LP64: their casts are needed on one or the other
#![allow(clippy::unnecessary_cast)]

use crate::astar::area_geom::EeHullRect;
use crate::astar::cm::{EeAStarCmFree, EeAStarCmGrid, EeAStarCmRecord, EeAStarCmShore, EeAStarCmTable};
use crate::astar::continent::{EeAStarContinentList, EE_ASTAR_CONTINENT_LISTS};
use crate::astar::continent_grid::EePoint;
use crate::astar::ffi::EeSparseArray;
use crate::astar::hull::EeHullPoint;
use crate::astar::objects::{AreaPayload, AreaTable};
use crate::astar::sector_rec::EeAStarSubSectorLink;

/// Each record's offset in its object (bytes from the object's address; the area kinds' from the derived class's,
/// which is also its `EEAIArea*`): the Rust objects' (`objects::LAYOUT`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAStarCmLayout {
    /// `EeAStarAreaRecord` in `EEAIArea`
    pub area_record: usize,
    /// `EEAIArea::mTiles`
    pub area_tiles: usize,
    pub continent: usize,
    pub path_area: usize,
    pub forest: usize,
    pub hill: usize,
    pub choke: usize,
    pub rect: usize,
    /// `EeAStarSectorRecord` in `EEAIPathSector`
    pub sector: usize,
    /// `EeAStarSubSectorRecord` in `EEAIPathSubSector`
    pub sub_sector: usize,
    /// `EEAIPathSubSector::mTiles`
    pub sub_tiles: usize,
}

// ---- the tile helpers over the safe `astar::objects` table

/// The forest `h`'s `GetResourceKind()` (game core 24: was the ambient host's `EaForestKind` case).
pub fn forest_resource_kind(h: u64) -> i32 {
    crate::astar::objects::with_forest(h, |f| f.resource_kind as i32).unwrap_or(0)
}

/// `SetNextRenewal`.
pub fn set_forest_next_renewal(h: u64, time: u32) {
    crate::astar::objects::with_forest(h, |f| f.next_renewal = time);
}

/// The empty-set result is the input point, also used for a retired town.
pub(crate) fn closest_town_tile(
    world: &crate::World,
    town: u64,
    point: EePoint,
    continent: Option<u16>,
) -> Option<EePoint> {
    let record = world.towns().get(town);
    if continent.is_some_and(|c| record.map_or(0, |r| r.town.mContinent) != c) {
        return None;
    }
    Some(record.map_or(point, |r| r.area.tiles.set.closest_point(point)))
}

/// The area `h`'s tile count (`GetNumTiles`).
pub fn area_tile_count(h: u64) -> i32 {
    crate::astar::objects::with_area(h, |_, t| t.set.size() as i32).unwrap_or(0)
}

/// The area `h`'s tiles (`GetTileSet().BuildPointList(list, 1)`).
pub fn area_tile_points(h: u64) -> Vec<EePoint> {
    let mut list = Vec::new();
    crate::astar::objects::with_area(h, |_, t| {
        t.set.points(crate::astar::sparse::PointList::All(1), &mut list);
    });
    list
}

/// Preserve table order, including repeated entries. Stale and dormant
/// forests have no pending renewal to serialize.
fn renewing_forests(areas: &AreaTable, handles: &[u64]) -> Vec<crate::units::world_save::ForestRenewal> {
    handles
        .iter()
        .filter_map(|&h| {
            let forest = areas.forest(h)?;
            let time = forest.rec.next_renewal;
            if time == 0 {
                return None;
            }
            let mut points = Vec::new();
            forest.base.tiles.set.points(crate::astar::sparse::PointList::All(1), &mut points);
            Some((time, points.into_iter().map(|p| (p.x, p.y)).collect()))
        })
        .collect()
}

#[cfg(not(test))]
pub fn saved_timers(world: &crate::World) -> crate::units::world_save::SavedTimers {
    let manager = super::world_view::RegisteredManager::in_world(world);
    let handles = manager.record().map_or(&[][..], |r| r.table(EeAStarCmTable::Forests));
    crate::units::world_save::SavedTimers {
        forests: renewing_forests(world.areas(), handles),
        schedule: crate::ai::next_game::schedule::snapshot(world),
    }
}

// ---- the tile lookups

impl EeAStarCmRecord {
    /// The listed sector of tile (x, y), none off the map or past the table.
    fn listed_sector(&self, x: i32, y: i32) -> Option<u64> {
        let index = self.sector_index(x, y)?;
        self.table(EeAStarCmTable::PathSectors).get(index).copied().filter(|&s| s != 0)
    }

    /// Find the last matching neighbor, preserving the hull capture for
    /// every candidate visited before the first successful sparse lookup.
    fn sector_continent(world: &crate::World, sector: u64, point: EePoint) -> u64 {
        let Some(sector) = world.areas().sector(sector) else { return 0 };
        sector
            .lists
            .neighbors
            .iter()
            .rev()
            .copied()
            .find(|&h| h != 0 && super::area_ops::area_contains_in(world, h, point))
            .unwrap_or_default()
    }

    pub fn find_continent(&self, x: i32, y: i32) -> u64 {
        let Some(sector) = self.listed_sector(x, y) else { return 0 };
        super::world_view::read_world(|world| Self::sector_continent(world, sector, EePoint { x, y }))
    }

    fn listed_continent_id(world: &crate::World, sector: u64, point: EePoint) -> u16 {
        let h = Self::sector_continent(world, sector, point);
        match world.areas().payload(h) {
            Some(AreaPayload::Continent(c)) => c.rec.id,
            _ => 0,
        }
    }

    pub(crate) fn category_at(&self, world: &crate::World, x: i32, y: i32) -> Option<u8> {
        let id = self.grid_continent_id(x, y).unwrap_or_else(|| {
            self.listed_sector(x, y).map_or(0, |sector| Self::listed_continent_id(world, sector, EePoint { x, y }))
        });
        let h = self.continent_of_id(id);
        if h == 0 {
            return None;
        }
        // The old getter returned zero for a missing nonzero object.
        Some(match world.areas().payload(h) {
            Some(AreaPayload::Continent(c)) => c.rec.category,
            _ => 0,
        })
    }

    /// The inline `GetContinentID(x, y)`: the grid's id, or `FindContinentID` without the grid; 0 off the map.
    pub fn continent_id_at(&self, x: i32, y: i32) -> u16 {
        self.grid_continent_id(x, y).unwrap_or_else(|| {
            let Some(sector) = self.listed_sector(x, y) else { return 0 };
            super::world_view::read_world(|world| Self::listed_continent_id(world, sector, EePoint { x, y }))
        })
    }

    /// `FindPathSubSector`: the first of the tile's sector's sub sectors (in id order) whose tiles hold it, 0 if none.
    pub fn find_sub_sector(&self, x: i32, y: i32) -> u64 {
        let Some(s) = self.listed_sector(x, y) else { return 0 };
        let tile = EePoint { x: x as i32, y: y as i32 };
        let subs: Vec<u64> =
            crate::astar::objects::with_sector(s, |sec| sec.lists.sub_sectors.iter().map(|e| e.sub).collect())
                .unwrap_or_default();
        subs.into_iter()
            .find(|&sub| crate::astar::objects::with_sub(sub, |_, tiles| tiles.set.contains(tile)).unwrap_or(false))
            .unwrap_or(0)
    }

    /// The inline `GetPathSubSectorID(x, y)`: the grid's id, or `FindPathSubSectorID` without it; 0 off the map.
    pub fn sub_sector_id_at(&self, x: i32, y: i32) -> u16 {
        if !((x as u32) < self.width && (y as u32) < self.height) {
            return 0;
        }
        if let Some(g) = self.sub_sector_ids.as_ref() {
            let at = self.width.wrapping_mul(x as u32).wrapping_add(y as u32) as usize;
            return g.get(at).copied().unwrap_or(0);
        }
        match self.find_sub_sector(x, y) {
            0 => 0,
            s => crate::astar::objects::with_sub(s, |rec, _| rec.id).unwrap_or(0),
        }
    }
}

// ---- the writers

/// The save block's encoding (`Writer` of EEAIContinentSave.cpp) or the capture's (every value 4 bytes).
struct Out {
    bytes: Vec<u8>,
    capture: bool,
}

impl Out {
    fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.u32(v as u32);
    }
    fn long(&mut self, v: i32) {
        self.i32(v as i32);
    }
    fn u16(&mut self, v: u16) {
        self.u32(v as u32);
    }
    fn flag(&mut self, v: bool) {
        if self.capture {
            self.i32(v as i32);
        } else {
            self.bytes.push(v as u8);
        }
    }
    fn point(&mut self, p: EeHullPoint) {
        self.long(p.x);
        self.long(p.y);
    }
    fn rect(&mut self, r: &EeHullRect) {
        self.long(r.bottom);
        self.long(r.left);
        self.long(r.right);
        self.long(r.top);
    }
    fn count(&mut self, n: usize) {
        if self.capture {
            self.i32(n as i32);
        } else {
            self.u32(n as u32);
        }
    }
    fn points(&mut self, ps: &[EeHullPoint]) {
        self.count(ps.len());
        for &p in ps {
            self.point(p);
        }
    }
    fn shorts(&mut self, vs: &[u16]) {
        self.count(vs.len());
        for &v in vs {
            self.u16(v);
        }
    }
    fn longs(&mut self, vs: &[i32]) {
        self.count(vs.len());
        for &v in vs {
            self.long(v);
        }
    }
    fn ulongs(&mut self, vs: &[u32]) {
        self.count(vs.len());
        for &v in vs {
            self.u32(v as u32);
        }
    }
}

/// `WriteSparse`: the set as `GetRaw` gives it.
fn write_sparse(o: &mut Out, s: &EeSparseArray) {
    let mut raw = Vec::new();
    s.set.raw(&mut raw);
    let mut at = 0usize;
    for _ in 0..2 {
        if at < raw.len() {
            o.i32(raw[at]);
            at += 1;
        }
    }
    let columns = if at < raw.len() {
        at += 1;
        raw[at - 1] as u32
    } else {
        0
    };
    o.u32(columns);
    let mut c = 0u32;
    while c < columns && at < raw.len() {
        let present = raw[at] != 0;
        at += 1;
        o.flag(present);
        c += 1;
        if !present || at + 1 >= raw.len() {
            continue;
        }
        o.i32(raw[at]);
        at += 1;
        let runs = raw[at] as u32;
        at += 1;
        o.u32(runs);
        let mut k = 0u32;
        while k < runs.wrapping_mul(2) && at < raw.len() {
            o.i32(raw[at]);
            at += 1;
            k += 1;
        }
    }
}

/// `WriteArea`: serial, type, tiles, hull, bounds.
fn write_area(o: &mut Out, a: &crate::astar::area::EeAStarAreaRecord, tiles: &EeSparseArray) {
    o.u32(a.serial as u32);
    o.long(a.area_type);
    write_sparse(o, tiles);
    o.points(a.hull_points());
    o.rect(&a.hull_bounds);
    o.point(a.hull_center);
    o.bytes.extend_from_slice(&a.hull_area.to_ne_bytes());
    o.rect(&a.bounds);
}

/// `ContinentIndex`: the first index of `c` in the continents, -1 for none or not listed.
fn continent_index(r: &EeAStarCmRecord, c: u64) -> i32 {
    if c == 0 {
        return -1;
    }
    r.table(EeAStarCmTable::Continents).iter().position(|&x| x == c).map_or(-1, |i| i as i32)
}

fn write_continents(o: &mut Out, r: &EeAStarCmRecord, cs: &[u64]) {
    o.u32(cs.len() as u32);
    for &c in cs {
        o.i32(continent_index(r, c));
    }
}

fn write_grid(o: &mut Out, bytes: Option<&[u8]>, len: usize) {
    o.flag(bytes.is_some());
    if let Some(b) = bytes {
        o.u32(len as u32);
        for k in 0..len {
            o.bytes.push(b.get(k).copied().unwrap_or(0));
        }
    }
}

fn u16_bytes(g: &[u16]) -> Vec<u8> {
    g.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

/// Write the serial entries in their original order. Prefer a manager
/// table over a player's list and the first slot over duplicate entries.
fn write_serials(o: &mut Out, r: &EeAStarCmRecord, world: &crate::World) {
    let areas = &r.tables().areas;
    o.u32(areas.len() as u32);
    if areas.is_empty() {
        return;
    }
    let order = [
        (EeAStarCmTable::Continents, 1),
        (EeAStarCmTable::Hills, 2),
        (EeAStarCmTable::PathAreas, 3),
        (EeAStarCmTable::Forests, 4),
        (EeAStarCmTable::ChokePoints, 5),
        (EeAStarCmTable::RectangleAreas, 6),
    ];

    let mut owners = std::collections::BTreeMap::new();
    for (t, owner) in order {
        for (i, &handle) in r.table(t).iter().enumerate() {
            if handle != 0 {
                owners.entry(handle).or_insert((owner, i as i32, -1));
            }
        }
    }
    if areas.iter().any(|a| a.area != 0 && !owners.contains_key(&a.area)) {
        crate::astar::cm_restore::add_owners(world, &mut owners);
    }
    for a in areas {
        let (owner, index, player) = owners.get(&a.area).copied().unwrap_or((0, -1, -1));
        o.u32(a.serial as u32);
        o.i32(owner);
        o.i32(index);
        o.i32(player);
        let area = crate::astar::objects::area_ref_in(world.areas(), world.towns(), a.area);
        o.u32(area.map_or(0, |record| record.area.serial as u32));
    }
}

const REGIONS_MAGIC: u32 = 0x4752_4d43; // "CMRG"
const REGIONS_FORMAT: u32 = 1;

/// `WriteRegions`: the save block.
pub fn write_regions(r: &EeAStarCmRecord) -> Vec<u8> {
    crate::astar::world_view::read_world(|world| write_regions_in(world, r))
}

/// All grids, area records, links and serials belong to one read. File I/O
/// happens after the complete block has been returned to the caller.
pub(super) fn write_regions_in(world: &crate::World, r: &EeAStarCmRecord) -> Vec<u8> {
    let store = world.areas();
    let mut o = Out { bytes: Vec::new(), capture: false };
    let t = r.tables();
    o.u32(REGIONS_MAGIC);
    o.u32(REGIONS_FORMAT);
    o.u32(r.width as u32);
    o.u32(r.height as u32);
    o.long(r.state);
    o.u32(r.last_serial as u32);
    o.long(r.l118);
    o.u16(r.next_path_area_id);
    o.u16(r.last_sub_sector_id);
    o.long(r.checksum);
    for v in [r.next_land_mass, r.next_water_body, r.next_space_region, r.next_surface_region] {
        o.long(v);
    }
    for v in [r.num_water_tiles, r.num_land_tiles, r.num_space_tiles, r.flags_width] {
        o.long(v);
    }
    o.flag(r.clearing);
    for v in r.next_ids {
        o.u16(v);
    }
    for v in [r.sector_size, r.sector_area, r.sectors_x, r.sectors_y] {
        o.long(v);
    }
    o.i32(r.archive_region_size());
    // the grids
    let tiles = (r.width as usize).wrapping_mul(r.height as usize);
    o.flag(r.tile_values.is_some());
    if let Some(g) = r.tile_values.as_ref() {
        for k in 0..tiles {
            o.long(g.get(k).copied().unwrap_or(0));
        }
    }
    let ids = r.continent_ids.as_ref().map(|g| u16_bytes(g));
    write_grid(&mut o, ids.as_deref(), tiles * 2);
    let subs = r.sub_sector_ids.as_ref().map(|g| u16_bytes(g));
    write_grid(&mut o, subs.as_deref(), tiles * 2);
    let flags = r.tile_flags.as_ref().map(|g| g.iter().map(|&b| b as u8).collect::<Vec<u8>>());
    let fw = r.flags_width as usize;
    write_grid(&mut o, flags.as_deref(), fw.wrapping_mul(fw));
    for x in 0..r.width as i64 {
        for y in 0..r.height as i64 {
            let v = crate::astar::cm_host::ai_value(world, x as i32, y as i32);
            o.bytes.push(v as u8);
        }
    }
    // the continents
    let continents = r.table(EeAStarCmTable::Continents);
    o.u32(continents.len() as u32);
    for &c in continents {
        o.flag(c != 0);
        if c == 0 {
            continue;
        }
        if let Some(AreaPayload::Continent(obj)) = store.payload(c) {
            write_area(&mut o, &obj.base.area, &obj.base.tiles);
            let rec = &obj.rec;
            let lists = rec.lists();
            o.points(lists.map_or(&[][..], |l| l.shore()));
            o.longs(lists.map_or(&[][..], |l| l.choke_points()));
            for k in 0..EE_ASTAR_CONTINENT_LISTS {
                o.shorts(lists.map_or(&[][..], |l| l.ids(continent_list(k))));
            }
            write_continents(&mut o, r, lists.map_or(&[][..], |l| l.neighbors()));
            for v in rec.counts {
                o.u16(v);
            }
            o.u32(rec.category as u32);
            o.u16(rec.id);
        }
    }
    // the hills, path areas, forests, choke points, rectangle areas
    for tbl in [
        EeAStarCmTable::Hills,
        EeAStarCmTable::PathAreas,
        EeAStarCmTable::Forests,
        EeAStarCmTable::ChokePoints,
        EeAStarCmTable::RectangleAreas,
    ] {
        let objects = r.table(tbl);
        o.u32(objects.len() as u32);
        for &h in objects {
            o.flag(h != 0);
            if h == 0 {
                continue;
            }
            if let Some(payload) = store.payload(h) {
                if let Some(base) = payload.area_base() {
                    write_area(&mut o, &base.area, &base.tiles);
                }
                write_fields(&mut o, payload);
            }
        }
    }
    // the sub sectors: every one listed by id or held by a sector, numbered from 1 in that order
    let mut numbered: Vec<u64> = Vec::new();
    let mut seen = std::collections::BTreeMap::new();
    for &s in r.table(EeAStarCmTable::PathSubSectors) {
        if s != 0 && !seen.contains_key(&s) {
            numbered.push(s);
            seen.insert(s, numbered.len() as u32);
        }
    }
    let sectors = r.table(EeAStarCmTable::PathSectors);
    for &s in sectors {
        if s == 0 {
            continue;
        }
        if let Some(sec) = store.sector(s) {
            for e in &sec.lists.sub_sectors {
                if e.sub != 0 && !seen.contains_key(&e.sub) {
                    numbered.push(e.sub);
                    seen.insert(e.sub, numbered.len() as u32);
                }
            }
        }
    }
    let number = |h: u64| -> u32 { seen.get(&h).copied().unwrap_or(0) };
    o.u32(sectors.len() as u32);
    for &s in sectors {
        o.flag(s != 0);
        if s == 0 {
            continue;
        }
        if let Some(rec) = store.sector(s) {
            o.u16(rec.id);
            o.rect(&rec.bounds);
            o.point(rec.center);
            write_continents(&mut o, r, rec.lists.neighbors.as_slice());
            o.shorts(rec.lists.path_area_ids.as_slice());
            let held = rec.lists.sub_sectors.as_slice();
            o.u32(held.len() as u32);
            for e in held {
                o.u16(e.id);
                o.u32(number(e.sub));
            }
        }
    }
    o.u32(numbered.len() as u32);
    for &s in &numbered {
        if let Some(sub) = store.sub_object(s) {
            let rec = &sub.rec;
            let tiles = &sub.tiles;
            let at = if rec.sector == 0 {
                -1
            } else {
                sectors.iter().position(|&x| x == rec.sector).map_or(-1, |i| i as i32)
            };
            o.i32(at);
            write_sparse(&mut o, tiles);
            let neighbors = rec.lists.neighbors.as_slice();
            o.u32(neighbors.len() as u32);
            for &n in neighbors {
                o.u32(number(n));
            }
            let links = rec.lists.links.as_slice();
            o.u32(links.len() as u32);
            for l in links {
                o.u16(l.id);
                o.u32(number(l.first));
                o.u32(number(l.second));
            }
            o.point(rec.location);
            o.long(rec.num_tiles);
            o.u16(rec.continent_id);
            o.u16(rec.path_area_id);
            o.u16(rec.id);
            o.long(rec.kind);
            o.long(rec.player_id);
            o.flag(rec.is_stale);
        }
    }
    let subs = r.table(EeAStarCmTable::PathSubSectors);
    o.u32(subs.len() as u32);
    for &s in subs {
        o.u32(number(s));
    }
    // the shore tiles, the free ids, the sectors' pending tiles
    o.points(&t.shore[EeAStarCmShore::Shore as usize]);
    o.points(&t.shore[EeAStarCmShore::IceShore as usize]);
    o.shorts(&t.free[EeAStarCmFree::SubSectors as usize]);
    o.shorts(&t.free[EeAStarCmFree::PathAreas as usize]);
    o.u32(t.sector_tiles.len() as u32);
    for s in &t.sector_tiles {
        o.u16(s.id);
        o.points(&s.tiles);
    }
    write_serials(&mut o, r, world);
    o.bytes
}

fn continent_list(k: usize) -> EeAStarContinentList {
    [
        EeAStarContinentList::Forests,
        EeAStarContinentList::PathAreas,
        EeAStarContinentList::Hills,
        EeAStarContinentList::IdsBc,
        EeAStarContinentList::IdsCc,
        EeAStarContinentList::IdsDc,
        EeAStarContinentList::IdsEc,
    ][k]
}

/// The kinds' `WriteFields` (hill, path area, forest, choke point, rectangle area).
fn write_fields(o: &mut Out, payload: &AreaPayload) {
    match payload {
        AreaPayload::Hill(obj) => {
            let r = &obj.rec;
            o.u16(r.continent_id);
            o.u16(r.id);
        }
        AreaPayload::PathArea(obj) => {
            let r = &obj.rec;
            o.shorts(r.sector_ids());
            o.u16(r.continent_id);
            o.u16(r.id);
            o.long(r.kind);
            o.long(r.unit_id);
            for v in [r.surface_region, r.water_body, r.land_mass, r.space_region] {
                o.u16(v);
            }
        }
        AreaPayload::Forest(obj) => {
            let r = &obj.rec;
            for v in [r.resource_kind, r.num_resources1, r.num_resources2, r.num_resources3, r.l78] {
                o.long(v);
            }
            o.u32(r.next_renewal as u32);
            o.u16(r.continent_id);
            o.u16(r.id);
        }
        AreaPayload::Choke(obj) => {
            let r = &obj.rec;
            o.ulongs(r.area_serials());
            o.long(r.index);
            o.u16(r.continent_id);
        }
        AreaPayload::Rect(obj) => {
            let r = &obj.rec;
            o.rect(&r.rect);
            for v in [r.scenario_area_id, r.num_land_tiles, r.num_water_tiles, r.num_space_tiles] {
                o.long(v);
            }
            o.u16(r.continent_id);
            o.u16(r.id);
        }
        _ => {}
    }
}

/// `EEContinentRegionsDigest`: the block's FNV-1a in an `unsigned long` (32 bits on Windows, 64 on LP64).
pub fn regions_digest(r: &EeAStarCmRecord) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for b in write_regions(r) {
        hash = (hash ^ b as u32).wrapping_mul(16_777_619);
    }
    hash
}

// ---- the capture (TEST ONLY: CNTR, CNTQ's digest)

fn cap_tiles(o: &mut Out, s: &EeSparseArray) {
    let n = s.set.size();
    o.i32(n);
    for i in 0..n.max(0) {
        let p = s.set.get(i);
        o.i32(p.x);
        o.i32(p.y);
    }
}

fn cap_area(o: &mut Out, h: u64) {
    crate::astar::objects::with_area(h, |a, tiles| {
        o.u32(a.serial as u32);
        o.long(a.area_type);
        o.rect(&a.bounds);
        o.point(a.hull_center);
        cap_tiles(o, tiles);
    });
}

fn cap_ids(o: &mut Out, objects: &[u64], id: impl Fn(u64) -> u16) {
    o.i32(objects.len() as i32);
    for &h in objects {
        o.i32(if h == 0 { -1 } else { id(h) as i32 });
    }
}

/// `EEAIContinentFill`: the CNTR record's bytes.
pub fn capture_fill(r: &EeAStarCmRecord) -> Vec<u8> {
    let mut o = Out { bytes: Vec::new(), capture: true };
    let t = r.tables();
    o.u32(r.width as u32);
    o.u32(r.height as u32);
    o.long(r.state);
    o.u32(r.last_serial as u32);
    o.u32(r.next_path_area_id as u32);
    o.u32(r.last_sub_sector_id as u32);
    for v in [r.num_water_tiles, r.num_land_tiles, r.num_space_tiles, r.flags_width] {
        o.long(v);
    }
    for v in [r.next_land_mass, r.next_water_body, r.next_space_region, r.next_surface_region, r.checksum] {
        o.long(v);
    }
    o.i32(r.clearing as i32);
    for v in r.next_ids {
        o.u32(v as u32);
    }
    o.i32(r.continent_ids.is_some() as i32);
    o.i32(r.sub_sector_ids.is_some() as i32);
    o.i32(r.tile_values.is_some() as i32);
    o.i32(r.tile_flags.is_some() as i32);
    for x in 0..r.width as i32 {
        for y in 0..r.height as i32 {
            o.u32(r.continent_id_at(x, y) as u32);
            o.u32(r.sub_sector_id_at(x, y) as u32);
            let at = (x as u32).wrapping_mul(r.width).wrapping_add(y as u32) as usize;
            o.long(r.tile_values.as_ref().map_or(0, |g| g.get(at).copied().unwrap_or(0)));
        }
    }
    match r.tile_flags.as_ref() {
        Some(f) => {
            let n = r.flags_width.wrapping_mul(r.flags_width);
            o.i32(n as i32);
            for k in 0..n.max(0) as usize {
                o.i32(f.get(k).copied().unwrap_or(false) as i32);
            }
        }
        None => o.i32(0),
    }
    let continent_id = |h: u64| crate::astar::objects::with_continent(h, |c| c.id).unwrap_or(0);
    let sub_id = |h: u64| crate::astar::objects::with_sub(h, |s, _| s.id).unwrap_or(0);
    let continents = r.table(EeAStarCmTable::Continents);
    o.i32(continents.len() as i32);
    for &c in continents {
        o.i32((c != 0) as i32);
        if c == 0 {
            continue;
        }
        cap_area(&mut o, c);
        let (neighbors, counts) = crate::astar::objects::with_continent(c, |rec| {
            o.u32(rec.id as u32);
            o.i32(rec.category as i32);
            let lists = rec.lists();
            o.points(lists.map_or(&[][..], |l| l.shore()));
            o.longs(lists.map_or(&[][..], |l| l.choke_points()));
            for k in 0..EE_ASTAR_CONTINENT_LISTS {
                o.shorts(lists.map_or(&[][..], |l| l.ids(continent_list(k))));
            }
            (lists.map_or_else(Vec::new, |l| l.neighbors().to_vec()), rec.counts)
        })
        .unwrap_or_default();
        cap_ids(&mut o, &neighbors, continent_id);
        for v in counts {
            o.u32(v as u32);
        }
    }
    let areas = r.table(EeAStarCmTable::PathAreas);
    o.i32(areas.len() as i32);
    for &h in areas {
        o.i32((h != 0) as i32);
        if h == 0 {
            continue;
        }
        cap_area(&mut o, h);
        crate::astar::objects::with_path_area(h, |p| {
            o.u32(p.id as u32);
            o.u32(p.continent_id as u32);
            o.long(p.kind);
            o.long(p.unit_id);
            for v in [p.surface_region, p.water_body, p.land_mass, p.space_region] {
                o.u32(v as u32);
            }
            o.shorts(p.sector_ids());
        });
    }
    let sectors = r.table(EeAStarCmTable::PathSectors);
    o.i32(sectors.len() as i32);
    for &s in sectors {
        o.i32((s != 0) as i32);
        if s == 0 {
            continue;
        }
        let (neighbors, path_area_ids, held) = crate::astar::objects::with_sector(s, |rec| {
            o.u32(rec.id as u32);
            o.rect(&rec.bounds);
            o.point(rec.center);
            (rec.lists.neighbors.clone(), rec.lists.path_area_ids.clone(), rec.lists.sub_sectors.clone())
        })
        .unwrap_or_default();
        cap_ids(&mut o, &neighbors, continent_id);
        o.shorts(&path_area_ids);
        o.i32(held.len() as i32);
        for e in &held {
            o.u32(e.id as u32);
            o.i32(if e.sub == 0 { -1 } else { sub_id(e.sub) as i32 });
        }
    }
    let subs = r.table(EeAStarCmTable::PathSubSectors);
    o.i32(subs.len() as i32);
    for &s in subs {
        o.i32((s != 0) as i32);
        if s == 0 {
            continue;
        }
        let sec_handle = crate::astar::objects::with_sub(s, |rec, _| rec.sector).unwrap_or(0);
        let sec_id = if sec_handle == 0 {
            -1
        } else {
            crate::astar::objects::with_sector(sec_handle, |sec| sec.id as i32).unwrap_or(-1)
        };
        let (neighbors, links) = crate::astar::objects::with_sub(s, |rec, tiles| {
            o.u32(rec.id as u32);
            o.long(rec.kind);
            o.point(rec.location);
            o.u32(rec.continent_id as u32);
            o.u32(rec.path_area_id as u32);
            o.long(rec.player_id);
            o.i32(rec.is_stale as i32);
            o.i32(sec_id);
            cap_tiles(&mut o, tiles);
            (rec.lists.neighbors.clone(), rec.lists.links.clone())
        })
        .unwrap_or_default();
        cap_ids(&mut o, &neighbors, sub_id);
        o.i32(links.len() as i32);
        for l in &links {
            o.u32(l.id as u32);
            o.i32(if l.first == 0 { -1 } else { sub_id(l.first) as i32 });
            o.i32(if l.second == 0 { -1 } else { sub_id(l.second) as i32 });
        }
    }
    let chokes = r.table(EeAStarCmTable::ChokePoints);
    o.i32(chokes.len() as i32);
    for &h in chokes {
        o.i32((h != 0) as i32);
        if h == 0 {
            continue;
        }
        cap_area(&mut o, h);
        crate::astar::objects::with_choke(h, |c| {
            o.long(c.index);
            o.u32(c.continent_id as u32);
            o.ulongs(c.area_serials());
        });
    }
    let hills = r.table(EeAStarCmTable::Hills);
    o.i32(hills.len() as i32);
    for &h in hills {
        o.i32((h != 0) as i32);
        if h == 0 {
            continue;
        }
        cap_area(&mut o, h);
        crate::astar::objects::with_hill(h, |k| {
            o.u32(k.continent_id as u32);
            o.u32(k.id as u32);
        });
    }
    let forests = r.table(EeAStarCmTable::Forests);
    o.i32(forests.len() as i32);
    for &h in forests {
        o.i32((h != 0) as i32);
        if h == 0 {
            continue;
        }
        cap_area(&mut o, h);
        crate::astar::objects::with_forest(h, |f| {
            for v in [f.resource_kind, f.num_resources1, f.num_resources2, f.num_resources3] {
                o.long(v);
            }
            o.u32(f.next_renewal as u32);
            o.u32(f.continent_id as u32);
            o.u32(f.id as u32);
        });
    }
    let rects = r.table(EeAStarCmTable::RectangleAreas);
    o.i32(rects.len() as i32);
    for &h in rects {
        o.i32((h != 0) as i32);
        if h != 0 {
            cap_area(&mut o, h);
        }
    }
    o.points(&t.shore[EeAStarCmShore::Shore as usize]);
    o.points(&t.shore[EeAStarCmShore::IceShore as usize]);
    o.shorts(&t.free[EeAStarCmFree::SubSectors as usize]);
    o.shorts(&t.free[EeAStarCmFree::PathAreas as usize]);
    o.i32(t.sector_tiles.len() as i32);
    for s in &t.sector_tiles {
        o.u32(s.id as u32);
        o.points(&s.tiles);
    }
    o.i32(t.areas.len() as i32);
    for a in &t.areas {
        o.u32(a.serial as u32);
        o.i32(if a.area == 0 {
            -1
        } else {
            crate::astar::objects::with_area(a.area, |rec, _| rec.area_type as i32).unwrap_or(-1)
        });
    }
    o.bytes
}

/// `EEAIContinentDigest`: the FNV-1a 64 of the CNTR bytes; 0 before the regions exist (no sectors to divide by).
pub fn capture_digest(r: &EeAStarCmRecord) -> u64 {
    if r.table(EeAStarCmTable::PathSectors).is_empty() || r.sector_size == 0 {
        return 0;
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in capture_fill(r) {
        hash = (hash ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

// ---- the reader

struct In<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl In<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.bytes.len() - self.at < n {
            return None;
        }
        let s = &self.bytes[self.at..self.at + n];
        self.at += n;
        Some(s)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
    fn long(&mut self) -> Option<i32> {
        self.i32().map(|v| v as i32)
    }
    fn u16(&mut self) -> Option<u16> {
        self.u32().map(|v| v as u16)
    }
    fn flag(&mut self) -> Option<bool> {
        self.take(1).map(|b| b[0] != 0)
    }
    fn point(&mut self) -> Option<EeHullPoint> {
        Some(EeHullPoint { x: self.long()?, y: self.long()? })
    }
    fn rect(&mut self) -> Option<EeHullRect> {
        Some(EeHullRect { bottom: self.long()?, left: self.long()?, right: self.long()?, top: self.long()? })
    }
    /// `Count`: a count no larger than the bytes left (every element takes at least one).
    fn count(&mut self) -> Option<usize> {
        let n = self.u32()? as usize;
        (n <= self.bytes.len() - self.at).then_some(n)
    }
    fn points(&mut self) -> Option<Vec<EeHullPoint>> {
        let n = self.count()?;
        (0..n).map(|_| self.point()).collect()
    }
    fn shorts(&mut self) -> Option<Vec<u16>> {
        let n = self.count()?;
        (0..n).map(|_| self.u16()).collect()
    }
    fn longs(&mut self) -> Option<Vec<i32>> {
        let n = self.count()?;
        (0..n).map(|_| self.long()).collect()
    }
    fn ulongs(&mut self) -> Option<Vec<u32>> {
        let n = self.count()?;
        (0..n).map(|_| self.u32().map(|v| v as u32)).collect()
    }
}

fn read_sparse(i: &mut In, s: &mut EeSparseArray) -> Option<()> {
    let mut raw = vec![i.i32()?];
    let second = i.i32()?;
    let columns = i.count()?;
    raw.push(second);
    raw.push(columns as i32);
    for _ in 0..columns {
        let present = i.flag()?;
        raw.push(present as i32);
        if !present {
            continue;
        }
        let size = i.i32()?;
        let runs = i.count()?;
        raw.push(size);
        raw.push(runs as i32);
        for _ in 0..runs * 2 {
            raw.push(i.i32()?);
        }
    }
    s.set.set_raw(&raw).then_some(())
}

/// `ReadArea`: serial and type set once the rest was read.
fn read_area(i: &mut In, a: &mut crate::astar::area::EeAStarAreaRecord, tiles: &mut EeSparseArray) -> Option<()> {
    let serial = i.u32()?;
    let kind = i.long()?;

    read_sparse(i, tiles)?;
    let points = i.points()?;
    let bounds = i.rect()?;
    let center = i.point()?;
    let b = i.take(4)?;
    let hull = f32::from_ne_bytes([b[0], b[1], b[2], b[3]]);
    a.set_hull_raw(&points, bounds, center, hull);
    a.bounds = i.rect()?;
    a.serial = serial as u32;
    a.area_type = kind;
    Some(())
}

fn read_fields(i: &mut In, payload: &mut AreaPayload) -> Option<()> {
    match payload {
        AreaPayload::Hill(obj) => {
            let r = &mut obj.rec;
            r.continent_id = i.u16()?;
            r.id = i.u16()?;
        }
        AreaPayload::PathArea(obj) => {
            let r = &mut obj.rec;
            r.sector_ids = i.shorts()?;
            r.continent_id = i.u16()?;
            r.id = i.u16()?;
            r.kind = i.long()?;
            r.unit_id = i.long()?;
            r.surface_region = i.u16()?;
            r.water_body = i.u16()?;
            r.land_mass = i.u16()?;
            r.space_region = i.u16()?;
        }
        AreaPayload::Forest(obj) => {
            let r = &mut obj.rec;
            r.resource_kind = i.long()?;
            r.num_resources1 = i.long()?;
            r.num_resources2 = i.long()?;
            r.num_resources3 = i.long()?;
            r.l78 = i.long()?;
            r.next_renewal = i.u32()? as u32;
            r.continent_id = i.u16()?;
            r.id = i.u16()?;
        }
        AreaPayload::Choke(obj) => {
            let r = &mut obj.rec;
            r.area_serials = i.ulongs()?;
            r.index = i.long()?;
            r.continent_id = i.u16()?;
        }
        AreaPayload::Rect(obj) => {
            let r = &mut obj.rec;
            r.rect = i.rect()?;
            r.scenario_area_id = i.long()?;
            r.num_land_tiles = i.long()?;
            r.num_water_tiles = i.long()?;
            r.num_space_tiles = i.long()?;
            r.continent_id = i.u16()?;
            r.id = i.u16()?;
        }
        _ => return None,
    }
    Some(())
}

fn delete_objects(store: &mut AreaTable, handles: &[u64]) {
    for &h in handles {
        store.free_by_handle(h);
    }
}

/// Deletes table `t`'s objects and empties it (`DeleteVectorContents`).
pub(super) fn delete_table(store: &mut AreaTable, r: &mut EeAStarCmRecord, t: EeAStarCmTable) {
    let handles = std::mem::take(&mut r.tables_mut().tables[t as usize]);
    delete_objects(store, &handles);
}

/// A table resized to `n`, the objects past it deleted (`KeepTable`).
fn keep_table(store: &mut AreaTable, r: &mut EeAStarCmRecord, t: EeAStarCmTable, n: usize) {
    let table = &mut r.tables_mut().tables[t as usize];
    if let Some(extra) = table.get(n..) {
        delete_objects(store, extra);
    }
    table.resize(n, 0);
}

/// `ReadTable`: entries present or not; new objects, or with `keep` the table's own where it has one.
fn read_table(store: &mut AreaTable, i: &mut In, r: &mut EeAStarCmRecord, t: EeAStarCmTable, keep: bool) -> Option<()> {
    let n = i.count()?;
    if keep {
        keep_table(store, r, t, n);
    } else {
        r.tables_mut().tables[t as usize] = vec![0; n];
    }
    for k in 0..n {
        let present = i.flag()?;
        if !present {
            let old = std::mem::take(&mut r.tables_mut().tables[t as usize][k]);
            delete_objects(store, &[old]);
            continue;
        }
        if r.tables().tables[t as usize][k] == 0 {
            r.tables_mut().tables[t as usize][k] = store.alloc(t).1;
        }
        let h = r.tables().tables[t as usize][k];
        let payload = store.payload_mut(h)?;
        let base = payload.area_base_mut()?;
        read_area(i, &mut base.area, &mut base.tiles)?;
        read_fields(i, payload)?;
    }
    Some(())
}

/// What the C++ finishes a load with: the saved serial counter and clearing flag, the towns and herds the saved
/// serial table named (player, id, serial).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    pub last_serial: u32,
    pub clearing: bool,
    pub towns: Vec<[i64; 3]>,
    pub herds: Vec<[i64; 3]>,
    pub unknown_owners: u32,
    pub unfiled_sub_sectors: u32,
}

/// `ReadRegions`: the manager's contents replaced by the block's; `None` on a bad block (the manager then half
/// made, as the C++'s), or for another map's.
#[allow(clippy::needless_range_loop, clippy::type_complexity)] // the C++'s index loops over parallel lists
pub(super) fn read_regions(world: &mut crate::World, r: &mut EeAStarCmRecord, bytes: &[u8]) -> Option<Loaded> {
    let mut i = In { bytes, at: 0 };
    if i.u32()? != REGIONS_MAGIC || i.u32()? != REGIONS_FORMAT {
        return None;
    }
    // the regions BuildRegions would make go; the continents and hills Clear made are kept as objects
    r.tables_mut().sector_tiles.clear();
    delete_objects(
        world.areas_mut(),
        &std::mem::take(&mut r.tables_mut().tables[EeAStarCmTable::ChokePoints as usize]),
    );
    delete_objects(world.areas_mut(), &std::mem::take(&mut r.tables_mut().tables[EeAStarCmTable::Forests as usize]));
    delete_objects(
        world.areas_mut(),
        &std::mem::take(&mut r.tables_mut().tables[EeAStarCmTable::RectangleAreas as usize]),
    );
    delete_objects(world.areas_mut(), &std::mem::take(&mut r.tables_mut().tables[EeAStarCmTable::PathAreas as usize]));
    delete_objects(
        world.areas_mut(),
        &std::mem::take(&mut r.tables_mut().tables[EeAStarCmTable::PathSectors as usize]),
    );
    r.last_sub_sector_id = 0;
    r.tables_mut().free[EeAStarCmFree::SubSectors as usize].clear();
    r.reset_sectors();
    r.tables_mut().tables[EeAStarCmTable::PathSubSectors as usize].clear();
    r.tables_mut().areas.clear();
    let mut loaded = Loaded::default();
    // the counters, read straight in (a short block leaves them half read, as the C++'s)
    let ok = (|| -> Option<()> {
        r.width = i.u32()? as u32;
        r.height = i.u32()? as u32;
        r.state = i.long()?;
        r.last_serial = i.u32()? as u32;
        r.l118 = i.long()?;
        r.next_path_area_id = i.u16()?;
        r.last_sub_sector_id = i.u16()?;
        r.checksum = i.long()?;
        r.next_land_mass = i.long()?;
        r.next_water_body = i.long()?;
        r.next_space_region = i.long()?;
        r.next_surface_region = i.long()?;
        r.num_water_tiles = i.long()?;
        r.num_land_tiles = i.long()?;
        r.num_space_tiles = i.long()?;
        r.flags_width = i.long()?;
        loaded.clearing = i.flag()?;
        for k in 0..7 {
            r.next_ids[k] = i.u16()?;
        }
        r.sector_size = i.long()?;
        r.sector_area = i.long()?;
        r.sectors_x = i.long()?;
        r.sectors_y = i.long()?;
        Some(())
    })();
    let region = i.long();
    let map = crate::world::MapView::from_world(world).map_or(-1, |m| m.size());
    ok?;
    let region = region?;
    if map < 0 || r.width != map as u32 || r.height != map as u32 {
        return None;
    }
    r.set_archive_region_size(region as i32);
    loaded.last_serial = r.last_serial;
    let tiles = (r.width as usize).wrapping_mul(r.height as usize);
    r.set_grid(EeAStarCmGrid::TileValues, None);
    if i.flag()? {
        r.set_grid(EeAStarCmGrid::TileValues, Some(tiles));
        for k in 0..tiles {
            let v = i.long()?;
            if let Some(g) = r.tile_values.as_mut() {
                g[k] = v;
            }
        }
    }
    for (grid, bytes) in [(EeAStarCmGrid::ContinentIds, tiles * 2), (EeAStarCmGrid::SubSectorIds, tiles * 2)] {
        r.set_grid(grid, None);
        if i.flag()? {
            if i.u32()? as usize != bytes {
                return None;
            }
            let data = i.take(bytes)?.to_vec();
            r.set_grid(grid, Some(bytes / 2));
            let g =
                if grid == EeAStarCmGrid::ContinentIds { r.continent_ids.as_mut() } else { r.sub_sector_ids.as_mut() };
            if let Some(g) = g {
                for (k, v) in g.iter_mut().enumerate() {
                    *v = u16::from_ne_bytes([data[2 * k], data[2 * k + 1]]);
                }
            }
        }
    }
    let fw = (r.flags_width as usize).wrapping_mul(r.flags_width as usize);
    r.set_grid(EeAStarCmGrid::TileFlags, None);
    if i.flag()? {
        if i.u32()? as usize != fw {
            return None;
        }
        let data = i.take(fw)?.to_vec();
        r.set_grid(EeAStarCmGrid::TileFlags, Some(fw));
        if let Some(g) = r.tile_flags.as_mut() {
            for (k, v) in g.iter_mut().enumerate() {
                *v = data[k] != 0;
            }
        }
    }

    for x in 0..r.width as i64 {
        for y in 0..r.height as i64 {
            let v = i.take(1)?[0] as i8;
            crate::astar::cm_host::set_ai_value(world, x as i32, y as i32, v);
        }
    }
    let store = world.areas_mut();
    // the continents first (the other parts name them by index); their neighbours once all are made
    let n = i.count()?;
    keep_table(store, r, EeAStarCmTable::Continents, n);
    let mut neighbors: Vec<Vec<i32>> = vec![Vec::new(); n];
    for k in 0..n {
        if !i.flag()? {
            let old = std::mem::take(&mut r.tables_mut().tables[EeAStarCmTable::Continents as usize][k]);
            delete_objects(store, &[old]);
            continue;
        }
        if r.tables().tables[EeAStarCmTable::Continents as usize][k] == 0 {
            r.tables_mut().tables[EeAStarCmTable::Continents as usize][k] = store.alloc(EeAStarCmTable::Continents).1;
        }
        let c = r.tables().tables[EeAStarCmTable::Continents as usize][k];
        let continent = store.continent_mut(c)?;
        let rec = &mut continent.rec;
        rec.lists_mut().neighbors_mut().clear();
        read_area(&mut i, &mut continent.base.area, &mut continent.base.tiles)?;
        let shore = i.points()?;
        let chokes = i.longs()?;
        let mut ids: Vec<Vec<u16>> = Vec::new();
        for _ in 0..EE_ASTAR_CONTINENT_LISTS {
            ids.push(i.shorts()?);
        }
        let lists: [&[u16]; EE_ASTAR_CONTINENT_LISTS] = std::array::from_fn(|q| ids[q].as_slice());
        rec.lists_mut().set(&shore, &chokes, lists);
        let count = i.count()?;
        for _ in 0..count {
            neighbors[k].push(i.i32()?);
        }
        let mut counts = [0u16; 7];
        for slot in &mut counts {
            *slot = i.u16()?;
        }
        let category = i.u32()?;
        let id = i.u16()?;

        rec.counts = counts;
        rec.category = category as u8;
        rec.id = id;
    }
    let continents = r.tables().tables[EeAStarCmTable::Continents as usize].clone();
    for (k, list) in neighbors.iter().enumerate() {
        if continents[k] == 0 {
            continue;
        }
        if let Some(c) = store.continent_mut(continents[k]) {
            let rec = &mut c.rec;
            let nbrs = rec.lists_mut().neighbors_mut();
            for &idx in list {
                let h = if idx >= 0 && (idx as usize) < n { continents[idx as usize] } else { 0 };
                nbrs.push(h);
            }
        }
    }
    read_table(store, &mut i, r, EeAStarCmTable::Hills, true)?;
    read_table(store, &mut i, r, EeAStarCmTable::PathAreas, false)?;
    read_table(store, &mut i, r, EeAStarCmTable::Forests, false)?;
    read_table(store, &mut i, r, EeAStarCmTable::ChokePoints, false)?;
    read_table(store, &mut i, r, EeAStarCmTable::RectangleAreas, false)?;
    // the sectors: made first, their sub sectors filed once those are made
    let n = i.count()?;
    let mut sectors = vec![0u64; n];
    let mut held: Vec<Vec<(u16, u32)>> = vec![Vec::new(); n];
    for k in 0..n {
        if !i.flag()? {
            continue;
        }
        let s = store.alloc(EeAStarCmTable::PathSectors).1;
        sectors[k] = s;
        let rec = store.sector_mut(s)?;
        rec.id = i.u16()?;
        rec.bounds = i.rect()?;
        rec.center = i.point()?;
        let count = i.count()?;
        for _ in 0..count {
            let idx = i.i32()?;
            let h = if idx >= 0 && (idx as usize) < continents.len() { continents[idx as usize] } else { 0 };
            rec.lists.neighbors.push(h);
        }
        rec.lists.path_area_ids = i.shorts()?;
        let count = i.count()?;
        for _ in 0..count {
            let key = i.u16()?;
            let number = i.u32()?;
            held[k].push((key, number));
        }
    }
    r.tables_mut().tables[EeAStarCmTable::PathSectors as usize] = sectors.clone();
    // the sub sectors (numbered from 1), then their neighbours and links
    let m = i.count()?;
    let mut subs = vec![0u64; m + 1];
    let mut links: Vec<(Vec<u32>, Vec<(u16, u32, u32)>)> = vec![(Vec::new(), Vec::new()); m + 1];
    for k in 1..=m {
        let s = store.alloc(EeAStarCmTable::PathSubSectors).1;
        subs[k] = s;
        let at = i.i32()?;
        let sub = store.sub_mut(s)?;
        let rec = &mut sub.rec;
        let tiles = &mut sub.tiles;
        read_sparse(&mut i, tiles)?;
        let count = i.count()?;
        rec.sector = if at >= 0 && (at as usize) < sectors.len() { sectors[at as usize] } else { 0 };
        for _ in 0..count {
            links[k].0.push(i.u32()?);
        }
        let count = i.count()?;
        for _ in 0..count {
            let key = i.u16()?;
            let first = i.u32()?;
            let second = i.u32()?;
            links[k].1.push((key, first, second));
        }
        rec.location = i.point()?;
        rec.num_tiles = i.long()?;
        rec.continent_id = i.u16()?;
        rec.path_area_id = i.u16()?;
        rec.id = i.u16()?;
        rec.kind = i.long()?;
        rec.player_id = i.long()?;
        rec.is_stale = i.flag()?;
    }
    let by_number = |number: u32| -> u64 { subs.get(number as usize).copied().unwrap_or(0) };
    let mut filed = vec![false; m + 1];
    for (s, list) in held.iter().enumerate() {
        if let Some(sec) = store.sector_mut(sectors[s]) {
            for &(key, number) in list {
                sec.lists.insert_sub(key, by_number(number));
                if (number as usize) <= m {
                    filed[number as usize] = true;
                }
            }
        }
    }
    for k in 1..=m {
        if let Some(sub) = store.sub_mut(subs[k]) {
            let rec = &mut sub.rec;
            for &number in &links[k].0 {
                rec.lists.neighbors.push(by_number(number));
            }
            for &(key, first, second) in &links[k].1 {
                rec.lists.insert_link(EeAStarSubSectorLink {
                    id: key,
                    first: by_number(first),
                    second: by_number(second),
                });
            }
        }
    }
    let n = i.count()?;
    let mut table_subs = vec![0u64; n];
    for entry in table_subs.iter_mut() {
        *entry = by_number(i.u32()?);
    }
    r.tables_mut().tables[EeAStarCmTable::PathSubSectors as usize] = table_subs;
    loaded.unfiled_sub_sectors = filed.iter().skip(1).filter(|&&f| !f).count() as u32;
    // the shore tiles, the free ids, the sectors' pending tiles
    let shore = i.points()?;
    let ice = i.points()?;
    let free_subs = i.shorts()?;
    let free_areas = i.shorts()?;
    let n = i.count()?;
    {
        let t = r.tables_mut();
        t.shore[EeAStarCmShore::Shore as usize] = shore;
        t.shore[EeAStarCmShore::IceShore as usize] = ice;
        t.free[EeAStarCmFree::SubSectors as usize] = free_subs;
        t.free[EeAStarCmFree::PathAreas as usize] = free_areas;
    }
    for _ in 0..n {
        let key = i.u16()?;
        let tiles = i.points()?;
        let t = r.tables_mut();
        t.remove_sector_tiles(key);
        for p in tiles {
            t.add_sector_tile(key, p);
        }
        if t.sector_tiles.iter().all(|s| s.id != key) {
            // `mSectorTiles[key] = tiles` with no tiles keeps an empty entry
            let at = t.sector_tiles.partition_point(|s| s.id < key);
            t.sector_tiles.insert(at, crate::astar::cm::SectorTiles { id: key, tiles: Vec::new() });
        }
    }
    // the serial table: the manager's own areas now, the herds and towns returned to the C++
    let n = i.count()?;
    for _ in 0..n {
        let serial = i.u32()? as u32;
        let owner = i.i32()?;
        let index = i.i32()?;
        let player = i.i32()?;
        let _ = i.u32()?;
        let at = index as usize;
        let from = |t: EeAStarCmTable| r.tables().tables[t as usize].get(at).copied().unwrap_or(0);
        let h = match owner {
            1 => from(EeAStarCmTable::Continents),
            2 => from(EeAStarCmTable::Hills),
            3 => from(EeAStarCmTable::PathAreas),
            4 => from(EeAStarCmTable::Forests),
            5 => from(EeAStarCmTable::ChokePoints),
            6 => from(EeAStarCmTable::RectangleAreas),
            7 => {
                loaded.towns.push([player as i64, index as i64, serial as i64]);
                0
            }
            8 => {
                loaded.herds.push([player as i64, index as i64, serial as i64]);
                0
            }
            _ => {
                loaded.unknown_owners += 1;
                0
            }
        };
        if h != 0 {
            r.tables_mut().add_area(serial, h);
        }
    }
    (i.at == bytes.len()).then_some(loaded)
}

impl EeAStarCmRecord {
    /// TEST ONLY: `EEAIContinentCapture(tag)`: one record of the manager's state under `tag` (CNTB, CNTR); nothing
    /// unless the capture is on.
    pub fn capture(&self, tag: u32, recording: &crate::app::capture::Recording) {
        if !recording.active() {
            return;
        }
        recording.commit(tag, &capture_fill(self));
    }
}

/// `EEWriteAreaBytes`: one area (`h` an `EEAIArea*`) as the save writes it.
pub fn area_bytes(world: &crate::World, h: u64) -> Vec<u8> {
    let mut o = Out { bytes: Vec::new(), capture: false };
    if let Some(base) = crate::astar::objects::area_ref_in(world.areas(), world.towns(), h) {
        write_area(&mut o, &base.area, &base.tiles);
    }
    o.bytes
}

/// `EEReadAreaBytes`: an area from those bytes; false unless they were exactly one area.
pub fn read_area_bytes(h: u64, block: &[u8]) -> bool {
    let mut i = In { bytes: block, at: 0 };
    crate::astar::objects::with_area(h, |a, tiles| read_area(&mut i, a, tiles)).flatten().is_some()
        && i.at == block.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn town_bytes_come_from_the_selected_save_world() {
        let mut world = crate::World::new();
        let (_, handle) = world.towns_mut().alloc_town(0);
        let town = world.towns_mut().get_mut(handle).unwrap();
        town.area.area.serial = 0x12345678;
        town.area.area.area_type = 5;
        let mut expected = Out { bytes: Vec::new(), capture: false };
        write_area(&mut expected, &town.area.area, &town.area.tiles);
        assert_eq!(area_bytes(&world, handle), expected.bytes);
        assert!(area_bytes(&crate::World::new(), handle).is_empty());
    }

    #[test]
    fn serials_keep_first_manager_slot_and_input_order() {
        use crate::astar::cm::EeAStarCmArea;
        let mut world = crate::World::new();
        let mut r = EeAStarCmRecord::new();
        let (_, h) = world.towns_mut().alloc_town(0);
        world.towns_mut().get_mut(h).unwrap().area.area.serial = 42;
        r.tables_mut().tables[EeAStarCmTable::Continents as usize] = vec![0, h, h];
        r.tables_mut().tables[EeAStarCmTable::Hills as usize] = vec![h];
        r.tables_mut().areas = vec![EeAStarCmArea { serial: 7, area: h }, EeAStarCmArea { serial: 8, area: 0 }];
        let mut o = Out { bytes: Vec::new(), capture: false };
        write_serials(&mut o, &r, &world);
        let expected = [2, 7, 1, 1, -1, 42, 8, 0, -1, -1, 0].map(i32::to_le_bytes);
        assert_eq!(o.bytes, expected.as_flattened());
    }

    #[test]
    fn category_lookup_prefers_grid_then_visits_sparse_neighbors_in_reverse_order() {
        use EeAStarCmTable as T;
        let mut world = crate::World::new();
        let mut cm = EeAStarCmRecord::new();
        cm.width = 4;
        cm.height = 4;
        cm.sector_size = 4;
        cm.sectors_x = 1;
        let sector = world.areas_mut().alloc(T::PathSectors).1;
        cm.tables_mut().tables[T::PathSectors as usize] = vec![0, sector];
        let mut add = |id, category| {
            let handle = world.areas_mut().alloc(T::Continents).1;
            let c = world.areas_mut().continent_mut(handle).unwrap();
            c.rec.id = id;
            c.rec.category = category;
            let p = EeHullPoint::new;
            c.base.area.set_hull(&[p(0, 0), p(3, 0), p(3, 3), p(0, 3)]);
            c.base.tiles.set.insert(EePoint { x: 1, y: 1 });
            handle
        };
        let first = add(1, 1);
        let second = add(2, 0);
        cm.tables_mut().tables[T::Continents as usize] = vec![0, first, second];
        world.areas_mut().sector_mut(sector).unwrap().lists.neighbors.extend([first, second, 0]);
        assert_eq!(cm.category_at(&world, 1, 1), Some(0));
        assert_eq!(cm.category_at(&world, 2, 1), None);
        assert_eq!(cm.category_at(&world, -1, 1), None);
        cm.continent_ids = Some(vec![1; 16].into_boxed_slice());
        assert_eq!(cm.category_at(&world, 1, 1), Some(1));
    }

    #[test]
    fn player_area_queries_follow_the_town_and_herd_lifetimes() {
        use crate::astar::{cm_host, cm_io, hull::EeHullPoint, objects};

        let town = objects::new_town_storage(0);
        let herd = objects::new_herd(9);
        let query = EePoint { x: 2, y: 1 };
        let closest = || crate::world::game_hooks::with_world(|w| closest_town_tile(w, town, query, None).unwrap());
        assert_eq!(closest(), query);
        objects::with_area(town, |area, tiles| {
            area.set_hull(&[
                EeHullPoint::new(0, 0),
                EeHullPoint::new(4, 0),
                EeHullPoint::new(4, 4),
                EeHullPoint::new(0, 4),
            ]);
            tiles.set.insert_all(&[EePoint { x: 1, y: 1 }, EePoint { x: 3, y: 1 }, EePoint { x: 8, y: 8 }]);
        })
        .unwrap();
        objects::with_area(herd, |_, tiles| tiles.set.insert(query)).unwrap();

        assert_eq!(cm_io::area_tile_count(town), 3);
        assert_eq!(cm_io::area_tile_count(herd), 1);
        assert!(cm_host::contains(town, 1, 1));
        assert!(!cm_host::contains(town, 2, 1)); // inside the hull, absent from the set
        assert!(!cm_host::contains(town, 8, 8)); // present in the set, outside the hull
        assert_eq!(closest(), EePoint { x: 3, y: 1 });

        objects::delete_town_storage(town);
        objects::delete_herd_storage(herd);
        assert!(!cm_host::contains(town, 1, 1));
        assert_eq!(cm_io::area_tile_count(herd), 0);
        assert_eq!(closest(), query);
    }

    fn set() -> EeSparseArray {
        EeSparseArray::default()
    }

    #[test]
    fn sparse_round_trip() {
        let mut s = set();
        s.set.create(&[EePoint { x: 2, y: 3 }, EePoint { x: 2, y: 4 }, EePoint { x: 5, y: 1 }]);
        let mut o = Out { bytes: Vec::new(), capture: false };
        write_sparse(&mut o, &s);
        let mut t = set();
        let mut i = In { bytes: &o.bytes, at: 0 };
        assert!(read_sparse(&mut i, &mut t).is_some());
        assert_eq!(i.at, o.bytes.len());
        let (mut a, mut b) = (Vec::new(), Vec::new());
        s.set.raw(&mut a);
        t.set.raw(&mut b);
        assert_eq!(a, b);
    }

    #[test]
    fn encodings() {
        let mut o = Out { bytes: Vec::new(), capture: false };
        o.u16(7);
        o.flag(true);
        o.shorts(&[1, 2]);
        assert_eq!(o.bytes, vec![7, 0, 0, 0, 1, 2, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
        let mut c = Out { bytes: Vec::new(), capture: true };
        c.flag(true);
        assert_eq!(c.bytes, vec![1, 0, 0, 0]);
        let mut i = In { bytes: &o.bytes, at: 0 };
        assert_eq!(i.u16(), Some(7));
        assert_eq!(i.flag(), Some(true));
        assert_eq!(i.shorts(), Some(vec![1, 2]));
        assert_eq!(i.u32(), None);
        // a count past the bytes left is refused
        let big = 100u32.to_le_bytes();
        assert_eq!(In { bytes: &big, at: 0 }.count(), None);
    }

    #[test]
    fn renewal_snapshot_keeps_table_order_and_ignores_missing_and_dormant_forests() {
        let mut w = crate::World::new();
        let mut add = |time, x| {
            let (_, h) = w.areas_mut().alloc(EeAStarCmTable::Forests);
            let AreaPayload::Forest(f) = w.areas_mut().payload_mut(h).unwrap() else { unreachable!() };
            f.rec.next_renewal = time;
            f.base.tiles.set.create(&[EePoint { x, y: 7 }]);
            h
        };
        let a = add(55, 3);
        let b = add(11, 4);
        let sleeping = add(0, 5);
        let wrong = w.areas_mut().alloc(EeAStarCmTable::Hills).1;
        assert_eq!(
            renewing_forests(w.areas(), &[0, b, wrong, sleeping, a, b]),
            [(11, vec![(4, 7)]), (55, vec![(3, 7)]), (11, vec![(4, 7)])]
        );
    }

    #[test]
    fn regions_round_trip_between_independent_worlds_without_nested_access() {
        use EeAStarCmTable as T;
        let mut src = crate::World::new();
        let mut r = EeAStarCmRecord::new();
        let mut handles = Vec::new();
        for table in [
            T::Continents,
            T::Hills,
            T::PathAreas,
            T::Forests,
            T::ChokePoints,
            T::RectangleAreas,
            T::PathSectors,
            T::PathSubSectors,
        ] {
            let (_, handle) = src.areas_mut().alloc(table);
            handles.push(handle);
            r.tables_mut().tables[table as usize] = vec![0, handle];
            if let Some(base) = src.areas_mut().payload_mut(handle).unwrap().area_base_mut() {
                base.area.serial = handles.len() as u32;
                base.tiles.set.create(&[EePoint { x: 3, y: 7 }]);
                r.tables_mut().add_area(base.area.serial, handle);
            }
        }
        let sec = handles[6];
        let sub = handles[7];
        src.areas_mut().sector_mut(sec).unwrap().lists.insert_sub(61, sub);
        src.areas_mut().sub_mut(sub).unwrap().rec.sector = sec;
        src.areas_mut().continent_mut(handles[0]).unwrap().rec.lists_mut().neighbors_mut().push(handles[0]);
        let bytes = write_regions_in(&src, &r);
        let mut dst = crate::World::new();
        dst.install_map(Box::new(crate::world::Map::new(1.0)));
        let mut loaded = EeAStarCmRecord::new();
        let (_, kept) = dst.areas_mut().alloc(T::Continents);
        loaded.tables_mut().tables[T::Continents as usize] = vec![0, kept];
        let info = read_regions(&mut dst, &mut loaded, &bytes).unwrap();
        assert_eq!(info.unfiled_sub_sectors, 0);
        assert_eq!(loaded.table(T::Continents)[1], kept);
        assert_eq!(dst.areas().len(), 8);
        assert_eq!(write_regions_in(&dst, &loaded), bytes);
        assert!(read_regions(&mut dst, &mut loaded, &bytes[..bytes.len() - 1]).is_none());
    }

    #[test]
    fn a_damaged_block_is_refused() {
        let r = &mut EeAStarCmRecord::new();
        assert!(read_regions(&mut crate::World::new(), r, &[1, 2, 3, 4, 5, 6, 7, 8]).is_none());
    }
}
