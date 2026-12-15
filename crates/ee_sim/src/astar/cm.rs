//! The continent manager's state (`EEAIContinentManager`, `ee/EEAIContinentManager.h`): its counters, the sector
//! grid's sizes and the four tile grids are `EeAStarCmRecord`, the C++ class's member (its scalars keep a fixed
//! address: `gMapWidth`, `gContinentManagerClearing` and the others alias them); the tables are Rust behind the
//! record's `tables`: the serial table of every area (`mAreas`), the objects by id of the eight kinds (continents,
//! path sectors, sub sectors, forests, path areas, hills, choke points, rectangle areas: the C++ objects' addresses,
//! 0 for none), the pending sector tiles (`mSectorTiles`), the shore lists and the free ids.
//!
//! The objects stay C++ (their classes are the types the AI uses); the tables hold their addresses as handles.
//!
//! RUST_PLAN 2.1: every container keeps the C++'s order: the serial table is `std::map<unsigned long, EEAIArea*>`'s
//! (sorted by serial; an insert of a present serial keeps the old entry), the pending tiles `std::map<unsigned
//! short, std::vector<EETileCoordinate>>`'s, the free ids are stacks (`push_back`, `back`/`pop_back`), the shore list
//! is sorted with `U2DPoint<long>::operator<` (`binary_search`).

use crate::astar::hull::EeHullPoint;

/// The tables by id (`EeAStarCmTable`'s numbers).
pub const EE_ASTAR_CM_TABLES: usize = 8;

/// Which table of objects by id (the C++ manager's vectors).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeAStarCmTable {
    /// `mContinents` (`EEAIContinent*` by its id)
    Continents = 0,
    /// `mPathSectors` (`EEAIPathSector*` by its id)
    PathSectors = 1,
    /// `mPathSubSectors` (`EEAIPathSubSector*` by its id; not owned: the sectors own them)
    PathSubSectors = 2,
    /// `mForests` (`EEAIForest*`)
    Forests = 3,
    /// `mPathAreas` (`EEAIPathArea*`)
    PathAreas = 4,
    /// `mHills` (`EEAIHill*`)
    Hills = 5,
    /// `mChokePoints` (`EEAIChokePoint*` by its index)
    ChokePoints = 6,
    /// `mRectangleAreas` (`EEAIRectangleArea*`)
    RectangleAreas = 7,
}

/// Which free id list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeAStarCmFree {
    /// `mFreeSubSectorIDs`
    SubSectors = 0,
    /// `mFreePathAreaIDs`
    PathAreas = 1,
}

/// Which shore list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeAStarCmShore {
    /// `mShoreTiles` (sorted after the grid is built)
    Shore = 0,
    /// `mIceShoreTiles`
    IceShore = 1,
}

/// Which tile grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeAStarCmGrid {
    /// `mTileValues` (`long` per tile)
    TileValues = 0,
    /// `mContinentIDs` (`unsigned short` per tile)
    ContinentIds = 1,
    /// `mPathSubSectorIDs` (`unsigned short` per tile)
    SubSectorIds = 2,
    /// `mTileFlags` (`bool`, `mFlagsWidth` squared: the continents' adjacency)
    TileFlags = 3,
}

/// One entry of the serial table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeAStarCmArea {
    /// the area's serial (`EEAIArea::GetSerial()` when added)
    pub serial: u32,
    /// the `EEAIArea*`
    pub area: u64,
}

/// One sector's pending tiles (`mSectorTiles`' entry).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SectorTiles {
    pub id: u16,
    pub tiles: Vec<EeHullPoint>,
}

/// The tables (opaque to C++).
#[derive(Debug, Default)]
pub struct EeAStarCmTables {
    /// Bound at registration, outside the manager's fixed scalar layout.
    pub(super) recording: Option<std::sync::Arc<crate::app::capture::Recording>>,
    // Stored separately from the live influence table, without changing manager field offsets.
    archive_region_size: Option<i32>,
    pub areas: Vec<EeAStarCmArea>,
    pub tables: [Vec<u64>; EE_ASTAR_CM_TABLES],
    pub sector_tiles: Vec<SectorTiles>,
    pub shore: [Vec<EeHullPoint>; 2],
    pub free: [Vec<u16>; 2],
}

/// `EEAIContinentManager`'s members ([`EeAStarCmRecord::new`]; dropped with it). The C layout: the game's storage
/// (`gContinentManager`) exports its scalars by their offsets (`gMapWidth`, `gContinentManagerClearing`, ...).
#[repr(C)]
#[derive(Debug, Default)]
pub struct EeAStarCmRecord {
    /// the tables
    tables: Box<EeAStarCmTables>,
    /// `mTileValues` (width x height; none: freed)
    pub tile_values: Option<Box<[i32]>>,
    /// `mContinentIDs` (width x height)
    pub continent_ids: Option<Box<[u16]>>,
    /// `mPathSubSectorIDs` (width x height)
    pub sub_sector_ids: Option<Box<[u16]>>,
    /// `mTileFlags` (flags_width squared: the continents' adjacency)
    pub tile_flags: Option<Box<[bool]>>,
    /// `mNextIDs`: the continental chains' next numbers by kind
    pub next_ids: [u16; 7],
    /// `mState` (2 while `Rebuild` repairs the path areas)
    pub state: i32,
    /// `mLastSerial`: the last area serial handed out
    pub last_serial: u32,
    /// `mL118` (only zeroed)
    pub l118: i32,
    /// `mNextPathAreaID`
    pub next_path_area_id: u16,
    /// `mLastSubSectorID`
    pub last_sub_sector_id: u16,
    /// `mChecksum`
    pub checksum: i32,
    /// `mNextID124`..`mNextID130`: the next land mass, water body, space region and surface region ids
    pub next_land_mass: i32,
    pub next_water_body: i32,
    pub next_space_region: i32,
    pub next_surface_region: i32,
    /// `mNumWaterTiles`, `mNumLandTiles`, `mNumSpaceTiles`
    pub num_water_tiles: i32,
    pub num_land_tiles: i32,
    pub num_space_tiles: i32,
    /// `mFlagsWidth`: the adjacency matrix's side (the continent count)
    pub flags_width: i32,
    /// `mWidth`, `mHeight`: the map's tiles
    pub width: u32,
    pub height: u32,
    /// `mClearing` (between `Clear` and the end of `BuildRegions`)
    pub clearing: bool,
    /// the sector grid (was `EEAIPathSectorRegionInformation`): tiles per sector side, its square, sectors per side
    pub sector_size: i32,
    pub sector_area: i32,
    pub sectors_x: i32,
    pub sectors_y: i32,
}

impl EeAStarCmTables {
    /// The serial table's index of `serial` (`Ok`) or where it goes (`Err`).
    fn find_area(&self, serial: u32) -> Result<usize, usize> {
        crate::order::search_by(&self.areas, |a| a.serial.cmp(&serial))
    }

    /// `mAreas.insert((serial, area))`: a present serial keeps its area.
    pub fn add_area(&mut self, serial: u32, area: u64) {
        if let Err(at) = self.find_area(serial) {
            self.areas.insert(at, EeAStarCmArea { serial, area });
        }
    }

    /// `RemoveArea`: erases `serial`; whether it was there.
    pub fn remove_area(&mut self, serial: u32) -> bool {
        match self.find_area(serial) {
            Ok(at) => {
                self.areas.remove(at);
                true
            }
            Err(_) => false,
        }
    }

    /// `GetArea`: the area of `serial`, 0 if none.
    pub fn area(&self, serial: u32) -> u64 {
        self.find_area(serial).map(|at| self.areas[at].area).unwrap_or(0)
    }

    /// `AddSectorTiles`' insert: `tile` appended to sector `id`'s pending tiles (a new entry in id order).
    pub fn add_sector_tile(&mut self, id: u16, tile: EeHullPoint) {
        match crate::order::search_by(&self.sector_tiles, |s| s.id.cmp(&id)) {
            Ok(at) => self.sector_tiles[at].tiles.push(tile),
            Err(at) => self.sector_tiles.insert(at, SectorTiles { id, tiles: vec![tile] }),
        }
    }

    /// `RemoveSectorTiles`: drops sector `id`'s pending tiles.
    pub fn remove_sector_tiles(&mut self, id: u16) {
        if let Ok(at) = crate::order::search_by(&self.sector_tiles, |s| s.id.cmp(&id)) {
            self.sector_tiles.remove(at);
        }
    }

    /// `NewSubSectorID` / `NewPathAreaID`'s free list: the last freed id.
    pub fn pop_free(&mut self, list: EeAStarCmFree) -> Option<u16> {
        self.free[list as usize].pop()
    }

    /// `std::binary_search` of `tile` in the sorted shore list.
    pub fn is_shore(&self, tile: EeHullPoint) -> bool {
        crate::order::search_by(&self.shore[EeAStarCmShore::Shore as usize], |p| point_cmp(p, &tile)).is_ok()
    }
}

/// `U2DPoint<long>::operator<`: the lower y first, then the larger x.
pub fn point_cmp(a: &EeHullPoint, b: &EeHullPoint) -> std::cmp::Ordering {
    a.y.cmp(&b.y).then(b.x.cmp(&a.x))
}

impl EeAStarCmRecord {
    /// The record of a new manager: no grids, every id and counter 0.
    pub fn new() -> Self {
        Self::default()
    }

    /// Region size written to the save and used to prune pending waypoints.
    pub fn archive_region_size(&self) -> i32 {
        self.tables.archive_region_size.unwrap_or(5)
    }

    pub(crate) fn set_archive_region_size(&mut self, size: i32) {
        self.tables.archive_region_size = Some(size);
    }

    /// The tables.
    pub fn tables(&self) -> &EeAStarCmTables {
        &self.tables
    }

    pub fn tables_mut(&mut self) -> &mut EeAStarCmTables {
        &mut self.tables
    }

    /// Table `table`'s entries (the objects' handles by id, 0 none).
    pub fn table(&self, table: EeAStarCmTable) -> &[u64] {
        &self.tables.tables[table as usize]
    }

    /// The object of table `table` at `index` (0: none or past the end).
    pub fn table_at(&self, table: EeAStarCmTable, index: usize) -> u64 {
        self.table(table).get(index).copied().unwrap_or(0)
    }

    /// A grid of `count` zeroed entries in place of the old one (`new T[count]` + `memset`); `count` none frees it.
    pub fn set_grid(&mut self, grid: EeAStarCmGrid, count: Option<usize>) {
        match grid {
            EeAStarCmGrid::TileValues => self.tile_values = count.map(|n| vec![0; n].into_boxed_slice()),
            EeAStarCmGrid::ContinentIds => self.continent_ids = count.map(|n| vec![0; n].into_boxed_slice()),
            EeAStarCmGrid::SubSectorIds => self.sub_sector_ids = count.map(|n| vec![0; n].into_boxed_slice()),
            EeAStarCmGrid::TileFlags => self.tile_flags = count.map(|n| vec![false; n].into_boxed_slice()),
        }
    }

    /// A grid's entry count (0: none).
    pub fn grid_len(&self, grid: EeAStarCmGrid) -> usize {
        match grid {
            EeAStarCmGrid::TileValues => self.tile_values.as_ref().map_or(0, |g| g.len()),
            EeAStarCmGrid::ContinentIds => self.continent_ids.as_ref().map_or(0, |g| g.len()),
            EeAStarCmGrid::SubSectorIds => self.sub_sector_ids.as_ref().map_or(0, |g| g.len()),
            EeAStarCmGrid::TileFlags => self.tile_flags.as_ref().map_or(0, |g| g.len()),
        }
    }

    /// `mTileFlags[row * mFlagsWidth + column]`: whether continents `row` and `column` touch (false without the
    /// matrix or past it).
    pub fn adjacent(&self, row: usize, column: usize) -> bool {
        let at = row.wrapping_mul(self.flags_width as usize).wrapping_add(column);
        self.tile_flags.as_ref().and_then(|f| f.get(at)).copied().unwrap_or(false)
    }

    /// `Reset`'s counters (the grids and the sector grid stay; the tables' objects are the C++'s to delete).
    pub fn reset_counters(&mut self) {
        self.last_serial = 0;
        self.l118 = 0;
        self.next_path_area_id = 0;
        self.last_sub_sector_id = 0;
        self.checksum = 0;
        self.next_land_mass = 0;
        self.next_water_body = 0;
        self.next_space_region = 0;
        self.next_surface_region = 0;
        self.flags_width = 0;
        self.width = 0;
        self.height = 0;
        self.state = 0;
        self.next_ids = [0; 7];
    }

    /// `EEAIPathSectorRegionInformation::Init`: the sector size, its square, and the sectors per side (the ceiling
    /// of the map's size over it).
    #[allow(clippy::unnecessary_cast)] // `c_long` is `i64` on LP64
    pub fn init_sectors(&mut self, map_size: i32, sector_size: i32) {
        self.sector_size = sector_size;
        self.sector_area = sector_size.wrapping_mul(sector_size);
        let per_side = crate::astar::sectors::sectors_per_side(map_size as i32, sector_size as i32) as i32;
        self.sectors_x = per_side;
        self.sectors_y = per_side;
    }

    /// `EEAIPathSectorRegionInformation::Reset`.
    pub fn reset_sectors(&mut self) {
        self.sector_size = 0;
        self.sector_area = 0;
        self.sectors_x = 0;
        self.sectors_y = 0;
    }

    /// `NewSubSectorID`: the last freed id, else `++mLastSubSectorID`.
    pub fn new_sub_sector_id(&mut self) -> u16 {
        match self.tables_mut().pop_free(EeAStarCmFree::SubSectors) {
            Some(id) => id,
            None => {
                self.last_sub_sector_id = self.last_sub_sector_id.wrapping_add(1);
                self.last_sub_sector_id
            }
        }
    }

    /// `NewPathAreaID`: the last freed id, else `mNextPathAreaID++`.
    pub fn new_path_area_id(&mut self) -> u16 {
        match self.tables_mut().pop_free(EeAStarCmFree::PathAreas) {
            Some(id) => id,
            None => {
                let id = self.next_path_area_id;
                self.next_path_area_id = id.wrapping_add(1);
                id
            }
        }
    }

    /// The inline `GetContinentID(x, y)`'s grid part: `Some(id)` on the map with the grid, `Some(0)` off it,
    /// `None` on the map without the grid (the C++ then searches: `FindContinentID`).
    pub fn grid_continent_id(&self, x: i32, y: i32) -> Option<u16> {
        // `inX < mWidth`: a long against an unsigned long (unsigned on both builds)
        if !((x as u32) < self.width && (y as u32) < self.height) {
            return Some(0);
        }
        let g = self.continent_ids.as_ref()?;
        let at = (x as u32).wrapping_mul(self.width).wrapping_add(y as u32) as usize;
        Some(g.get(at).copied().unwrap_or(0))
    }

    /// The path sector table's index of tile (x, y) (`GetPathSector`: `x / size * sectorsX + y / size + 1`), none
    /// off the map.
    pub fn sector_index(&self, x: i32, y: i32) -> Option<usize> {
        if !((x as u32) < self.width && (y as u32) < self.height) || self.sector_size == 0 {
            return None;
        }
        let sx = x / self.sector_size;
        let sy = y / self.sector_size;
        Some(sx.wrapping_mul(self.sectors_x).wrapping_add(sy).wrapping_add(1) as usize)
    }

    /// The continents adjacent to `id` (`GetConnectedIDs` with `with_self`, `GetAdjacentIDs` without): empty for
    /// an id past the matrix.
    pub fn adjacent_ids(&self, id: u16, with_self: bool) -> Vec<u16> {
        if !((id as i32) < self.flags_width) {
            return Vec::new();
        }
        match self.tile_flags.as_ref() {
            Some(f) => crate::astar::queries::adjacent_ids(f, self.flags_width as usize, id, with_self),
            None => Vec::new(),
        }
    }
}

impl EeAStarCmRecord {
    /// `Reset`'s part on the record and tables: the counters, the serial table, the pending tiles, the shore lists
    /// and the free path area ids (the caller deletes the objects first and empties the object tables).
    pub fn reset_tables(&mut self) {
        self.reset_counters();
        let t = self.tables_mut();
        t.areas.clear();
        t.sector_tiles.clear();
        for s in t.shore.iter_mut() {
            s.clear();
        }
        t.free[EeAStarCmFree::PathAreas as usize].clear();
    }

    /// `DeletePathSectors`' part after the sectors are deleted: the last sub sector id, its free ids, the sector grid.
    pub fn sectors_deleted(&mut self) {
        self.tables_mut().tables[EeAStarCmTable::PathSectors as usize].clear();
        self.last_sub_sector_id = 0;
        self.tables_mut().free[EeAStarCmFree::SubSectors as usize].clear();
        self.reset_sectors();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> EeAStarCmRecord {
        EeAStarCmRecord::new()
    }

    #[test]
    fn serial_table_is_a_map() {
        let mut r = record();
        let t = r.tables_mut();
        t.add_area(5, 0x50);
        t.add_area(2, 0x20);
        t.add_area(9, 0x90);
        t.add_area(5, 0x55); // present: kept
        assert_eq!(
            t.areas.iter().map(|a| (a.serial, a.area)).collect::<Vec<_>>(),
            vec![(2, 0x20), (5, 0x50), (9, 0x90)]
        );
        assert_eq!(t.area(5), 0x50);
        assert_eq!(t.area(6), 0);
        assert!(t.remove_area(5));
        assert!(!t.remove_area(5));
        assert_eq!(t.areas.len(), 2);
    }

    #[test]
    fn sector_tiles_by_id() {
        let mut r = record();
        let t = r.tables_mut();
        t.add_sector_tile(7, EeHullPoint { x: 1, y: 2 });
        t.add_sector_tile(3, EeHullPoint { x: 4, y: 5 });
        t.add_sector_tile(7, EeHullPoint { x: 6, y: 7 });
        assert_eq!(t.sector_tiles.iter().map(|s| s.id).collect::<Vec<_>>(), vec![3, 7]);
        assert_eq!(t.sector_tiles[1].tiles.len(), 2);
        t.remove_sector_tiles(3);
        t.remove_sector_tiles(4);
        assert_eq!(t.sector_tiles.len(), 1);
    }

    #[test]
    fn new_ids_reuse_the_last_freed() {
        let mut r = record();
        assert_eq!(r.new_sub_sector_id(), 1);
        assert_eq!(r.new_sub_sector_id(), 2);
        r.tables_mut().free[EeAStarCmFree::SubSectors as usize].extend_from_slice(&[9u16, 4]);
        assert_eq!(r.new_sub_sector_id(), 4);
        assert_eq!(r.new_sub_sector_id(), 9);
        assert_eq!(r.new_sub_sector_id(), 3);
        assert_eq!(r.new_path_area_id(), 0);
        assert_eq!(r.new_path_area_id(), 1);
    }

    #[test]
    fn grids_and_lookups() {
        let mut r = record();
        r.width = 4;
        r.height = 4;
        assert_eq!(r.grid_continent_id(1, 1), None);
        assert_eq!(r.grid_continent_id(-1, 1), Some(0));
        r.set_grid(EeAStarCmGrid::ContinentIds, Some(16));
        r.continent_ids.as_mut().unwrap()[4 + 2] = 3;
        assert_eq!(r.grid_continent_id(1, 2), Some(3));
        assert_eq!(r.grid_continent_id(4, 0), Some(0));
        r.set_grid(EeAStarCmGrid::ContinentIds, None);
        assert!(r.continent_ids.is_none());
        r.init_sectors(4, 3);
        assert_eq!((r.sector_area, r.sectors_x, r.sectors_y), (9, 2, 2));
        assert_eq!(r.sector_index(0, 0), Some(1));
        assert_eq!(r.sector_index(3, 1), Some(3));
        assert_eq!(r.sector_index(3, 3), Some(4));
        assert_eq!(r.sector_index(4, 3), None);
    }

    #[test]
    fn shore_and_adjacency() {
        let mut r = record();
        // sorted with `U2DPoint<long>::operator<`: by y, then the larger x first
        let tiles = [
            EeHullPoint { x: 2, y: 0 },
            EeHullPoint { x: 2, y: 3 },
            EeHullPoint { x: 1, y: 3 },
            EeHullPoint { x: 1, y: 5 },
        ];
        r.tables_mut().shore[EeAStarCmShore::Shore as usize].extend_from_slice(&tiles);
        assert!(r.tables().is_shore(EeHullPoint { x: 2, y: 3 }));
        assert!(r.tables().is_shore(EeHullPoint { x: 1, y: 3 }));
        assert!(r.tables().is_shore(EeHullPoint { x: 1, y: 5 }));
        assert!(!r.tables().is_shore(EeHullPoint { x: 2, y: 4 }));
        r.flags_width = 3;
        r.set_grid(EeAStarCmGrid::TileFlags, Some(9));
        let flags = r.tile_flags.as_mut().unwrap();
        flags[3 + 2] = true;
        flags[3 + 1] = true;
        assert!(r.adjacent(1, 2));
        assert!(!r.adjacent(2, 1));
        assert_eq!(r.adjacent_ids(1, true), vec![2, 1]);
        assert_eq!(r.adjacent_ids(1, false), vec![2]);
        assert!(r.adjacent_ids(3, true).is_empty());
    }
}

#[test]
fn archive_region_size_belongs_to_the_manager() {
    let mut first = EeAStarCmRecord::new();
    let second = EeAStarCmRecord::new();
    assert_eq!(first.archive_region_size(), 5);
    for size in [1, 17, 257, 0, 5] {
        first.set_archive_region_size(size);
        assert_eq!(first.archive_region_size(), size);
        assert_eq!(second.archive_region_size(), 5);
    }
}
