//! The continent manager's build passes whole (was EEAIContinentManager.cpp and EEAIChokePoint.cpp): the
//! continents and their grid (`CreateContinents`), the hills, the path areas, forests, path sectors and sub sectors
//! with their links (`CreatePathAreas`, `CreatePathSectors`, `LinkSubSectorGrid`), the region ids
//! (`CreatePathAreaKind`), the choke points (`EEAIBuildChokePoints`, `PruneChokePoints`), the scenario areas, the
//! continental chains, `Clear`, `BuildRegions`, `Reset` and the sector rebuild (`Rebuild`, `RelinkSubSectors`).
//!
//! Each pass drives the fills (flood.rs) over the world view (world_view.rs) as the C++ did, makes the objects
//! (objects.rs) and files them in the record. The queries the passes made through the manager's public members
//! (`GetPathAreaAt`, `GetForestAt`, `RepairPathArea`) are the queries with their CNTQ records (cm_queries.rs). No
//! reference to the record lives across a fill's run: the view reads the registered record while it runs.
//!
//! RUST_PLAN 2.1: the C++'s loops (from the last tile, x outer), its maps by id (`BTreeMap`), its set of path areas
//! by address (`BTreeSet` of the handles), its f32 sums.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::collections::{BTreeMap, BTreeSet};
use std::ptr::NonNull;

use crate::astar::area_ops;
use crate::astar::cm::{EeAStarCmGrid, EeAStarCmRecord, EeAStarCmTable};
use crate::astar::cm_io;
use crate::astar::cm_queries;
use crate::astar::continent::EeAStarContinentList;
use crate::astar::continent_grid::{self, EePoint};
use crate::astar::ffi::EeAStarViewCallbacks;
use crate::astar::flood::{self, ChainGraph, EeAStarFlood, EeAStarFloodKind, EeAStarFloodState};
use crate::astar::hull::EeHullPoint;
use crate::astar::manager::{self, EeScenarioArea, PruneHost};
use crate::astar::objects::{self, AreaPayload};
use crate::astar::path_area_kind::{EeMapEdges, EePathAreaIDs};
use crate::astar::storage::AStarRect;
use crate::astar::tile_kind::EeTileUnit;
use crate::astar::world_view::{world_view_callbacks, EeAStarWorldView};
use crate::world::{TileView, UnitView};

// the kinds (ee/EEAIKindIDs.h)
const AREA_CONTINENT: i32 = 1;
const AREA_CHOKE_POINT: i32 = 2;
const AREA_FOREST: i32 = 3;
const AREA_HILL: i32 = 7;
const AREA_RECTANGLE: i32 = 8;
const AREA_PATH_AREA: i32 = 10;
const CATEGORY_LAND: u8 = 1;
const CATEGORY_WATER: u8 = 2;
const CATEGORY_CLIFF: u8 = 3;
const CATEGORY_SPACE: u8 = 4;
const PATH_NONE: i32 = 0;
const PATH_WATER_BODY: i32 = 1;
const PATH_LAND_MASS: i32 = 2;
const PATH_SPACE_REGION: i32 = 3;
const PATH_NON_SPACE: i32 = 4;
const TILE_FOREST: i32 = 4;
const TILE_UNIT_OBSTACLE: i32 = 0xc;
const TERRAIN_CLIFF: i32 = 9;
const RESOURCE_WOOD: i64 = 3;
const CATEGORY_GATE: u64 = 0x19;
const TYPE_DOCK: u64 = 0x24;
const TYPE_NAVY_YARD: u64 = 0x41;
const TYPE_SPACE_DOCK: u64 = 0x2d8;
const TYPE_SPACE_TURRET: u64 = 0x302;
const TYPE_ORBITAL_STATION: u64 = 0x31f;
/// "CNTB", "CNTR"
const CNTB: u32 = 0x4254_4e43;
const CNTR: u32 = 0x5254_4e43;

/// One caller's borrowed session. No borrow survives a fill, capture or
/// callback. A region pass never changes owners during a nested operation.
#[derive(Clone, Copy)]
pub(super) struct RegionOwner<'a>(pub(super) &'a dyn crate::world::game_hooks::GameWorld);

impl RegionOwner<'_> {
    #[track_caller]
    pub(super) fn inspect<R>(self, read: impl FnOnce(&crate::World) -> R) -> R {
        let mut read = Some(read);
        let mut value = None;
        self.0.read(std::panic::Location::caller(), &mut |w| value = Some(read.take().expect("one region read")(w)));
        value.expect("region owner read")
    }
    #[track_caller]
    pub(super) fn update<R>(self, edit: impl FnOnce(&mut crate::World) -> R) -> R {
        let mut edit = Some(edit);
        let mut value = None;
        self.0.write(std::panic::Location::caller(), &mut |w| value = Some(edit.take().expect("one region write")(w)));
        value.expect("region owner write")
    }
}

#[cfg(test)]
pub(super) struct Fixture;
#[cfg(test)]
impl crate::world::game_hooks::GameWorld for Fixture {
    fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
        crate::world::game_hooks::with_world(f);
    }
    fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
        crate::world::game_hooks::with_world_mut(f);
    }
}

/// Capture the pass geometry, never a map reference across a fill or capture.
/// The caller's handle enables the callbacks. The RTS header chooses the map,
/// which may be older than the most recently installed map during loading.
struct Pass<'a> {
    session: RegionOwner<'a>,
    recording: std::sync::Arc<crate::app::capture::Recording>,
    handle: u64,
    published: u64,
    size: i32,
    region: i32,
    keep_continent_ids: bool,
    edges: EeMapEdges,
    step: f32,
}

#[derive(Clone, Copy)]
struct Terrain {
    kind: i32,
    height: f32,
}

impl Pass<'_> {
    fn tile_in<'w>(&self, world: &'w crate::World, x: i32, y: i32) -> Option<TileView<'w>> {
        let map = world.map_by_handle(self.published)?;
        map.tile(i64::from(x), i64::from(y)).map(TileView::from_tile)
    }

    fn row_in(&self, world: &crate::World, x: i32, row: &mut Vec<Option<Terrain>>) {
        row.clear();
        let map = world.map_by_handle(self.published);
        row.extend((0..self.size).map(|y| {
            let tile = map?.tile(i64::from(x), i64::from(y))?;
            Some(Terrain { kind: tile.terrain_type(), height: tile.height() })
        }));
    }

    /// Reuse one row and read the next after the preceding fills have finished.
    fn row(&self, x: i32, row: &mut Vec<Option<Terrain>>) {
        self.session.inspect(|world| self.row_in(world, x, row));
    }
}

/// A fill and its view (`EEAIAStarView` of the pass's map).
struct Fill {
    f: Box<EeAStarFlood>,
    cb: EeAStarViewCallbacks,
}

impl Fill {
    fn new(kind: EeAStarFloodKind, machine: i32, p: &Pass<'_>) -> Fill {
        let f = Box::new(EeAStarFlood::new(kind, machine, p.size));
        let cb = world_view_callbacks(EeAStarWorldView {
            map: p.handle,
            quiet: false,
            notes: crate::astar::search_note::Notes::new(p.recording.clone()),
            ..Default::default()
        });
        Fill { f, cb }
    }
    fn state_ref(&self) -> &EeAStarFloodState {
        self.f.state()
    }
    fn state(&mut self) -> &mut EeAStarFloodState {
        self.f.state_mut()
    }
    fn init(&mut self, w: i32, h: i32) {
        self.f.init(w, h)
    }
    fn id(&self, x: i32, y: i32) -> u32 {
        self.f.id_at(x, y)
    }
    fn corners(&mut self, on: bool) {
        self.f.set_check_corners(on)
    }
    fn run(&mut self, x: i32, y: i32, gx: i32, gy: i32) {
        self.f.run((x, y), (gx, gy), &self.cb)
    }
    fn collect(&mut self, id: u32) -> Vec<EePoint> {
        self.f.collect(id);
        self.f.tiles().to_vec()
    }
    fn finish(&mut self, bounds: Option<AStarRect>) {
        self.f.finish(bounds)
    }
}

// ---- the record, briefly (never across a fill's run)

/// The registered record as the passes change it: each borrow is brief, never across a fill's run (the view reads
/// the registered record while a fill runs, so no reference to it may live then).
struct Cm(NonNull<EeAStarCmRecord>);

/// Publish a restored town or herd under a fresh serial before its owner
/// adds it to the player list. No area borrow spans table insertion.
pub fn register_player_area_in(owner: &dyn crate::world::game_hooks::GameWorld, handle: u64) {
    let session = RegionOwner(owner);
    let mut cm = Cm::for_session(session).expect("live continent manager");
    let serial = cm.new_serial();
    session.update(|world| objects::restore_serial(world, handle, Some(serial))).expect("live town or herd");
    cm.rec_mut().tables_mut().add_area(serial, handle);
}

#[cfg(not(test))]
pub(crate) fn register_player_area(handle: u64) {
    let mut cm = Cm::registered().expect("live continent manager");
    let serial = cm.new_serial();
    crate::astar::world_view::write_world(|world| objects::restore_serial(world, handle, Some(serial)))
        .expect("live town or herd");
    cm.rec_mut().tables_mut().add_area(serial, handle);
}

impl Cm {
    /// The registered record (none before the game made it).
    fn for_session(session: RegionOwner<'_>) -> Option<Cm> {
        session.inspect(|w| NonNull::new(w.continent_record.load(std::sync::atomic::Ordering::Relaxed)).map(Cm))
    }
    #[cfg(not(test))]
    fn registered() -> Option<Cm> {
        NonNull::new(crate::astar::world_view::cm_ptr()).map(Cm)
    }

    fn rec(&mut self) -> &EeAStarCmRecord {
        self.rec_mut()
    }

    fn rec_mut(&mut self) -> &mut EeAStarCmRecord {
        // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
        unsafe { crate::world::unit_arrays::mut_at(self.0.as_ptr() as usize) }
    }

    fn resize(&mut self, t: EeAStarCmTable, n: usize) {
        self.rec_mut().tables_mut().tables[t as usize].resize(n, 0);
    }

    fn set(&mut self, t: EeAStarCmTable, id: usize, h: u64) {
        if let Some(slot) = self.rec_mut().tables_mut().tables[t as usize].get_mut(id) {
            *slot = h;
        }
    }

    fn at(&mut self, t: EeAStarCmTable, id: usize) -> u64 {
        self.rec().table_at(t, id)
    }

    /// Register filled areas in ascending ID order, preserving their original
    /// serial assignment and the insertion order in each continent's list.
    fn register_areas(
        &mut self,
        store: &mut objects::AreaTable,
        areas: BTreeMap<u16, (u64, u16)>,
        table: EeAStarCmTable,
        list: EeAStarContinentList,
    ) {
        for (id, (handle, continent)) in areas {
            let serial = self.new_serial();
            let Some(base) = store.payload_mut(handle).and_then(AreaPayload::area_base_mut) else { continue };
            base.area.serial = serial;
            self.set(table, id as usize, handle);
            let c = self.at(EeAStarCmTable::Continents, continent as usize);
            if let Some(c) = store.continent_mut(c) {
                c.rec.lists_mut().add_id(list, id);
            }
            self.rec_mut().tables_mut().add_area(serial, handle);
        }
    }

    fn new_serial(&mut self) -> u32 {
        self.rec_mut().next_area_serial()
    }
}

/// `Create(tiles)` of an area of the manager's kinds, then `UpdateBounds(gWorld.mInfluenceTable)`.
fn create_area(base: &mut objects::EeAStarAreaObj, area_type: i32, tiles: &[EePoint], p: &Pass<'_>) -> AStarRect {
    let area = &mut base.area;
    area.area_type = area_type;
    base.tiles.set.create(tiles);
    area_ops::update_hull_captured(&p.recording, area, &base.tiles, p.region);
    area.update_bounds(p.region);
    let b = area.hull_bounds;
    AStarRect { bottom: b.bottom as i32, left: b.left as i32, right: b.right as i32, top: b.top as i32 }
}

/// `EEAITileUnits`: the units of a map tile, in its list's order.
pub(crate) fn tile_units_in(world: &crate::World, tl: &TileView<'_>) -> Vec<EeTileUnit> {
    tl.units_in(world).flatten().map(|u| tile_unit(world, &u)).collect()
}

fn tile_unit(world: &crate::World, u: &UnitView<'_>) -> EeTileUnit {
    let c = u.class_in(world);
    let unit_type = c.map_or(0, |c| c.unit_type());
    EeTileUnit {
        wood: c.is_some_and(|c| c.unit_class().fields.mResourceType as i64 == RESOURCE_WOOD),
        has_amount: u.resource_amount() > 0,
        blocks: c.is_some_and(|c| c.blocks_tile()),
        gate: c.is_some_and(|c| c.category() == CATEGORY_GATE),
        wall: c.is_some_and(|c| c.wall()),
        foundation: u.is_complex() && u.complex_fields().mIsFoundation,
        alive: u.hit_points() > 0,
        dock: unit_type == TYPE_DOCK || unit_type == TYPE_NAVY_YARD,
        space_dock: unit_type == TYPE_SPACE_DOCK || unit_type == TYPE_SPACE_TURRET || unit_type == TYPE_ORBITAL_STATION,
        id: u.id() as i32,
    }
}

// ---- the continents

impl Cm {
    /// `CreateContinents(map)`.
    fn create_continents(&mut self, p: &Pass<'_>) -> Vec<u8> {
        let mut fill = Fill::new(EeAStarFloodKind::Continent, 6, p);
        let mut continents = BTreeMap::new();
        fill.init(p.size, p.size);
        let edges = p.edges;
        let mut row = Vec::new();
        for x in (0..p.size).rev() {
            p.row(x, &mut row);
            for y in (0..p.size).rev() {
                if fill.id(x, y) != 0 {
                    continue;
                }
                let Some(tl) = row[y as usize] else { continue };
                fill.corners(crate::astar::path_area_kind::check_corners(tl.kind, TERRAIN_CLIFF, x, y, &edges));
                fill.run(x, y, p.size, p.size);
                let id = fill.state().next_id as u16;
                let tiles = fill.collect(id as u32);
                let mut obj = Box::<objects::EeAStarContinentObj>::default();
                obj.rec.id = id;
                obj.rec.category = fill.state().continent.kind;
                let bounds = create_area(&mut obj.base, AREA_CONTINENT, &tiles, p);
                let category = obj.rec.category;
                let count = obj.base.tiles.set.size() as i32;
                let h = objects::publish(p.session, AreaPayload::Continent(obj));
                fill.finish(Some(bounds));
                continents.insert(id, (h, category, count));
                fill.state().next_id += 1;
            }
        }
        p.session.update(|world| self.rec_mut().delete_continents(world.areas_mut()));
        self.resize(EeAStarCmTable::Continents, fill.state().next_id as usize);
        // Reuse the fill's classifications for the grid and hills, in table order.
        let mut categories = vec![0; fill.state_ref().next_id as usize];
        p.session.update(|w| {
            for (id, (h, category, n)) in continents {
                categories[id as usize] = category;
                let rec = self.rec_mut();
                match category {
                    CATEGORY_WATER => rec.num_water_tiles += n,
                    CATEGORY_SPACE => rec.num_space_tiles += n,
                    _ => rec.num_land_tiles += n,
                }
                let serial = self.new_serial();
                if let Some(c) = w.areas_mut().continent_mut(h) {
                    c.base.area.serial = serial;
                }
                self.rec_mut().tables_mut().add_area(serial, h);
                self.set(EeAStarCmTable::Continents, id as usize, h);
            }
        });
        self.create_continent_grid(&fill, p, &categories);
        categories
    }
}

impl Cm {
    /// `CreateContinentGrid(fill, map)`.
    fn create_continent_grid(&mut self, fill: &Fill, p: &Pass<'_>, categories: &[u8]) {
        let size = p.size as usize;
        {
            let rec = self.rec_mut();
            rec.width = p.size as u32;
            rec.height = p.size as u32;
            rec.set_grid(EeAStarCmGrid::ContinentIds, Some(size * size));
            rec.flags_width = fill.state_ref().next_id as i32;
            let w = rec.flags_width as usize;
            rec.set_grid(EeAStarCmGrid::TileFlags, Some(w * w));
        }
        let mut ids = vec![0u16; size * size];
        let mut kinds = vec![0u8; size * size];
        let mut terrain = vec![0i32; size * size];
        let mut row = Vec::new();
        for x in 0..p.size {
            p.row(x, &mut row);
            for y in 0..p.size {
                let i = x as usize * size + y as usize;
                ids[i] = fill.id(x, y) as u16;
                kinds[i] = fill.f.extra_at(x, y) as u8;
                terrain[i] = row[y as usize].map_or(-1, |t| t.kind);
            }
        }
        let fill_tiles: Vec<crate::astar::continent_grid::FillTile> =
            ids.iter().zip(&kinds).map(|(&id, &kind)| crate::astar::continent_grid::FillTile { id, kind }).collect();
        let grid = crate::astar::continent_grid::create_continent_grid(
            p.size,
            &fill_tiles,
            &terrain,
            categories,
            categories.len() as i32,
        );
        p.session.update(|w| self.rec_mut().apply_continent_grid(w.areas_mut(), grid));
    }
}

impl Cm {
    /// `CreateHills(map)`.
    fn create_hills(&mut self, p: &Pass<'_>, categories: &[u8]) {
        let step = p.step;
        let mut fill = Fill::new(EeAStarFloodKind::Hill, 10, p);
        let mut hills = BTreeMap::new();
        fill.init(p.size, p.size);
        fill.corners(false);
        let mut row = Vec::new();
        for x in (0..p.size).rev() {
            p.row(x, &mut row);
            for y in (0..p.size).rev() {
                let id = self.rec().continent_id_at(x as i32, y as i32);
                if self.rec().continent_of_id(id) == 0 {
                    continue;
                }
                let category = categories[id as usize];
                if category == CATEGORY_WATER || category == CATEGORY_SPACE || fill.id(x, y) != 0 {
                    continue;
                }
                let Some(tl) = row[y as usize] else { continue };
                let level = crate::astar::world_view::height_level(tl.height, step);
                if tl.kind == TERRAIN_CLIFF || level < 4 {
                    continue;
                }
                fill.run(x, y, p.size, p.size);
                let id = fill.state().next_id as u16;
                let tiles = fill.collect(id as u32);
                let mut obj = Box::<objects::EeAStarHillObj>::default();
                obj.rec.id = id;
                let continent_id = fill.state().hill.continent_id;
                obj.rec.continent_id = continent_id;
                let bounds = create_area(&mut obj.base, AREA_HILL, &tiles, p);
                let h = objects::publish(p.session, AreaPayload::Hill(obj));
                fill.finish(Some(bounds));
                hills.insert(id, (h, continent_id));
                fill.state().next_id += 1;
            }
        }
        self.resize(EeAStarCmTable::Hills, fill.state().next_id as usize);
        p.session
            .update(|w| self.register_areas(w.areas_mut(), hills, EeAStarCmTable::Hills, EeAStarContinentList::Hills));
    }
}

// ---- the path areas, forests and region ids

/// A path area fill's areas (`EEAIAStarPathAreaGoal`'s maps) and, in a kind pass, the map's path areas by tile.
struct PathAreaFill {
    fill: Fill,
    path_areas: BTreeMap<u16, (u64, u16)>,
    forests: BTreeMap<u16, (u64, u16)>,
    /// `x * size + y`
    areas: Vec<u64>,
    size: usize,
}

impl Cm {
    /// `EEAIAssignKindIDs`: the next kind id to every path area under the tiles and to their continents' lists.
    fn assign_kind_ids(&mut self, session: RegionOwner<'_>, pf: &PathAreaFill, tiles: &[EePoint]) {
        let mode = pf.fill.state_ref().path_area.mode;
        let kind_id = pf.fill.state_ref().next_kind_id;
        let cm = self.rec();
        session.update(|world| {
            let store = world.areas_mut();
            // Keep deterministic AreaId slot order, independent of the transient handles.
            let mut ids = BTreeSet::new();
            for t in tiles.iter().rev() {
                let (x, y) = (t.x as u32 as usize, t.y as u32 as usize);
                if x < pf.size && y < pf.size {
                    if let Some(id) = store.id_of(pf.areas[pf.size * x + y]) {
                        ids.insert(id);
                    }
                }
            }
            for id in ids {
                let Some(area) = store.path_area_mut(id) else { continue };
                let (field, list) = match mode {
                    PATH_WATER_BODY => (&mut area.rec.water_body, EeAStarContinentList::IdsBc),
                    PATH_SPACE_REGION => (&mut area.rec.space_region, EeAStarContinentList::IdsDc),
                    PATH_LAND_MASS => (&mut area.rec.land_mass, EeAStarContinentList::IdsCc),
                    _ => (&mut area.rec.surface_region, EeAStarContinentList::IdsEc),
                };
                *field = kind_id;
                let c = cm.table_at(EeAStarCmTable::Continents, area.rec.continent_id as usize);
                if let Some(continent) = store.continent_mut(c) {
                    continent.rec.lists_mut().add_id(list, kind_id);
                }
            }
        });
    }
}

impl Cm {
    /// `CreateAreas`: a new path area (and a forest for forest tiles) of the filled tiles, or in a kind pass the next
    /// kind id; then the fill finished.
    fn path_area_create(&mut self, pf: &mut PathAreaFill, p: &Pass<'_>) {
        let next_id = pf.fill.state_ref().next_id as u32;
        let tiles = pf.fill.collect(next_id);
        let st = pf.fill.state();
        if st.path_area.mode == PATH_NONE {
            let id = st.next_id as u16;
            let mut obj = Box::<objects::EeAStarPathAreaObj>::default();
            let continent_id = st.path_area.continent_id;
            let kind = st.path_area.kind;
            obj.rec.id = id;
            obj.rec.continent_id = continent_id;
            obj.rec.kind = kind as i32;
            create_area(&mut obj.base, AREA_PATH_AREA, &tiles, p);
            if kind == TILE_UNIT_OBSTACLE {
                obj.rec.unit_id = st.path_area.owner_id as i32;
            }
            let h = objects::publish(p.session, AreaPayload::PathArea(obj));
            pf.path_areas.insert(id, (h, continent_id));
            st.next_id += 1;
            if kind == TILE_FOREST {
                let mut obj = Box::<objects::EeAStarForestObj>::default();
                let forest_id = st.path_area.next_forest_id;
                let resources = st.path_area.resources;
                obj.rec.id = forest_id;
                obj.rec.continent_id = continent_id;
                create_area(&mut obj.base, AREA_FOREST, &tiles, p);
                obj.rec.num_resources1 = resources[0] as i32;
                obj.rec.num_resources3 = resources[2] as i32;
                obj.rec.num_resources2 = resources[1] as i32;
                obj.rec.update_resource_kind();
                let f = objects::publish(p.session, AreaPayload::Forest(obj));
                pf.forests.insert(forest_id, (f, continent_id));
                st.path_area.next_forest_id = st.path_area.next_forest_id.wrapping_add(1);
            }
        } else {
            st.next_kind_id = st.next_kind_id.wrapping_add(1);
            self.assign_kind_ids(p.session, pf, &tiles);
        }
        pf.fill.finish(None);
    }
}

impl Cm {
    /// `GetPathAreas(map, areas)`: the path area of every tile (the manager's `GetPathAreaAt`, its CNTQ records).
    fn path_areas_by_tile(&mut self, p: &Pass<'_>) -> Vec<u64> {
        let size = p.size as usize;
        let mut out = vec![0u64; size * size];
        let mut row = Vec::new();
        for x in (0..p.size).rev() {
            p.row(x, &mut row);
            for y in (0..p.size).rev() {
                let rec = self.rec();
                let i = x as usize * size + y as usize;
                out[i] = if (x as u32) < rec.width && (y as u32) < rec.height && row[y as usize].is_some() {
                    rec.area_at(crate::astar::cm_queries::CmArea::PathArea, x as i32, y as i32)
                } else {
                    0
                };
            }
        }
        out
    }
}

impl Cm {
    /// `CreatePathAreaKind(map, kind)`.
    fn create_path_area_kind(&mut self, p: &Pass<'_>, kind: i32) {
        let mut pf = PathAreaFill {
            fill: Fill::new(EeAStarFloodKind::PathArea, 0xe, p),
            path_areas: BTreeMap::new(),
            forests: BTreeMap::new(),
            areas: Vec::new(),
            size: p.size as usize,
        };
        let mut flag = false;
        pf.fill.init(p.size, p.size);
        pf.fill.corners(true);
        pf.areas = self.path_areas_by_tile(p);
        let edges = p.edges;
        let mut row = Vec::new();
        for x in (0..p.size).rev() {
            p.row(x, &mut row);
            for y in (0..p.size).rev() {
                let Some(tl) = row[y as usize] else { continue };
                let h = pf.areas[x as usize * pf.size + y as usize];
                let (ids, units) = p.session.inspect(|world| {
                    let ids = match world.areas().payload(h) {
                        Some(AreaPayload::PathArea(area)) => {
                            let a = &area.rec;
                            EePathAreaIDs {
                                present: true,
                                kind: a.kind as i32,
                                land_mass: a.land_mass,
                                water_body: a.water_body,
                                space_region: a.space_region,
                                surface_region: a.surface_region,
                            }
                        }
                        _ => EePathAreaIDs::default(),
                    };
                    let units = p.tile_in(world, x, y).map_or_else(Vec::new, |tile| tile_units_in(world, &tile));
                    (ids, units)
                });
                let terrain = tl.kind;
                if !crate::astar::path_area_kind::starts_fill(kind, terrain, x, y, &edges, &ids, &units, &mut flag) {
                    continue;
                }
                pf.fill.state().path_area.mode = kind;
                // terrain 3 here, as the original
                pf.fill.corners(crate::astar::path_area_kind::check_corners(terrain, 3, x, y, &edges));
                pf.fill.run(x, y, p.size, p.size);
                self.path_area_create(&mut pf, p);
            }
        }
        let next = pf.fill.state().next_kind_id as i32;
        let rec = self.rec_mut();
        match kind {
            PATH_LAND_MASS => rec.next_land_mass = next,
            PATH_WATER_BODY => rec.next_water_body = next,
            PATH_SPACE_REGION => rec.next_space_region = next,
            PATH_NON_SPACE => rec.next_surface_region = next,
            _ => {}
        }
    }
}

impl Cm {
    /// `CreatePathAreas(map)`.
    fn create_path_areas(&mut self, p: &Pass<'_>) {
        let mut pf = PathAreaFill {
            fill: Fill::new(EeAStarFloodKind::PathArea, 0xe, p),
            path_areas: BTreeMap::new(),
            forests: BTreeMap::new(),
            areas: Vec::new(),
            size: 0,
        };
        pf.fill.init(p.size, p.size);
        pf.fill.corners(true);
        for x in (0..p.size).rev() {
            for y in (0..p.size).rev() {
                if self.rec().continent_at(x as i32, y as i32) == 0 || pf.fill.id(x, y) != 0 {
                    continue;
                }
                pf.fill.run(x, y, p.size, p.size);
                self.path_area_create(&mut pf, p);
            }
        }
        let count = pf.fill.state().next_id as u16;
        self.resize(EeAStarCmTable::PathAreas, count as usize);
        self.rec_mut().next_path_area_id = count;
        p.session.update(|w| {
            self.register_areas(
                w.areas_mut(),
                pf.path_areas,
                EeAStarCmTable::PathAreas,
                EeAStarContinentList::PathAreas,
            )
        });
        self.resize(EeAStarCmTable::Forests, pf.fill.state().path_area.next_forest_id as usize);
        p.session.update(|w| {
            self.register_areas(w.areas_mut(), pf.forests, EeAStarCmTable::Forests, EeAStarContinentList::Forests)
        });
        let areas = std::sync::Arc::from(pf.fill.f);
        self.create_path_sectors(p, areas);
        p.session.update(|w| {
            let areas = w.areas_mut();
            let record = self.rec();
            for &s in record.table(EeAStarCmTable::PathSubSectors).iter().rev() {
                let Some(sub) = areas.sub(s) else { continue };
                let c = record.table_at(EeAStarCmTable::Continents, sub.continent_id as usize);
                let sector = sub.sector;
                if c != 0 {
                    if let Some(sector) = areas.sector_mut(sector) {
                        sector.add_neighbor(c, true);
                    }
                }
            }
        });
    }
}

// ---- the path sectors and sub sectors

/// `ComputeCenterPoint(true)` of a sub sector's tiles (`U2DComputeCenterPoint`).
fn center_point(tiles: &crate::astar::ffi::EeSparseArray) -> EeHullPoint {
    let mut points: Vec<EePoint> = Vec::new();
    tiles.set.points(crate::astar::sparse::PointList::All(1), &mut points);
    let n = points.len() as i32;
    let mut center = EeHullPoint::default();
    if points.is_empty() {
        return center;
    }
    let (mut fx, mut fy) = (0.0f32, 0.0f32);
    for p in points.iter().rev() {
        fx += p.x as i32 as f32 / n as f32;
        fy += p.y as i32 as f32 / n as f32;
    }
    center = EeHullPoint::new(fx as i32, fy as i32);
    let hp = |p: &EePoint| EeHullPoint::new(p.x as i32, p.y as i32);
    let d2 = |a: EeHullPoint, b: EeHullPoint| {
        let (dx, dy) = (a.x.wrapping_sub(b.x), a.y.wrapping_sub(b.y));
        dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
    };
    if !points.iter().any(|p| hp(p) == center) {
        let mut closest = hp(points.last().unwrap());
        let mut best = d2(center, closest);
        for p in points[..points.len() - 1].iter().rev() {
            let d = d2(center, hp(p));
            if d <= best {
                closest = hp(p);
                best = d;
            }
        }
        center = closest;
    }
    center
}

impl Cm {
    /// `EEAIPathSectorCreate`: a sub sector of the sorted filled tiles under a new id, in its sector and `out`.
    fn sub_sector_create(
        &mut self,
        session: RegionOwner<'_>,
        fill: &mut Fill,
        sector: u64,
        out: &mut BTreeMap<u16, u64>,
    ) {
        let id = self.rec_mut().new_sub_sector_id();
        let mut tiles = fill.collect(id as u32);
        let st = fill.state().sector.clone();
        let mut sub = Box::<objects::EeAStarSubSectorObj>::default();
        tiles.sort_by(|a, b| continent_grid::point_cmp(*a, *b));
        let (sr, sub_tiles) = (&mut sub.rec, &mut sub.tiles);
        sr.sector = sector;
        sr.id = id;
        sr.continent_id = st.continent_id;
        sr.path_area_id = st.path_area_id;
        sr.num_tiles = st.tile_count as i32;
        sub_tiles.set.create(&tiles);
        sr.kind = (if !st.classify_tiles { st.path_area_kind } else { st.kind }) as i32;
        let s = objects::publish(session, AreaPayload::SubSector(sub));
        out.insert(id, s);
        fill.finish(None);
    }
}

fn sector_rect(session: RegionOwner<'_>, s: u64) -> AStarRect {
    let b = session.inspect(|w| w.areas().sector(s).map(|sec| sec.bounds).unwrap_or_default());
    AStarRect { bottom: b.bottom as i32, left: b.left as i32, right: b.right as i32, top: b.top as i32 }
}

impl Cm {
    /// `CreatePathSectors(map, areas)`: `areas` the path area fill (its id grid).
    fn create_path_sectors(&mut self, p: &Pass<'_>, areas: std::sync::Arc<EeAStarFlood>) {
        let mut fill = Fill::new(EeAStarFloodKind::PathSector, 0xf, p);
        let mut subs: BTreeMap<u16, u64> = BTreeMap::new();
        let mut id: u16 = 1;
        p.session.update(|world| self.rec_mut().delete_path_sectors(world.areas_mut()));
        let sizes = crate::astar::sectors::sector_sizes(p.edges.half);
        self.rec_mut().set_archive_region_size(sizes.region_size as i32);
        fill.init(p.size, p.size);
        self.rec_mut().init_sectors(p.size as i32, sizes.sector_size as i32);
        let (sx, sy, sector_size) = (self.rec().sectors_x, self.rec().sectors_y, self.rec().sector_size);
        self.resize(EeAStarCmTable::PathSectors, (sx * sy + 1) as usize);
        for x in 0..sx {
            for y in 0..sy {
                let mut obj = Box::<objects::EeAStarSectorObj>::default();
                let sid = id;
                id = id.wrapping_add(1);
                let rect = crate::astar::sectors::sector_rect(x as i32, y as i32, sector_size as i32, p.size);
                let sr = &mut obj.rec;
                sr.id = sid;
                sr.center = EeHullPoint::new(rect.center_x as i32, rect.center_y as i32);
                sr.bounds.top = rect.top as i32;
                sr.bounds.left = rect.left as i32;
                sr.bounds.bottom = rect.bottom as i32;
                sr.bounds.right = rect.right as i32;
                let s = objects::publish(p.session, AreaPayload::Sector(obj));
                self.set(EeAStarCmTable::PathSectors, sid as usize, s);
            }
        }
        fill.corners(false);
        fill.state().sector.path_area_storage = Some(areas);
        let mut row = Vec::new();
        for i in (0..p.size).rev() {
            p.row(i, &mut row);
            for j in (0..p.size).rev() {
                if fill.id(i, j) != 0 || row[j as usize].is_none() {
                    continue;
                }
                let s = self.rec().sector_at(i as i32, j as i32);
                fill.state().sector.sector_bounds = sector_rect(p.session, s);
                fill.run(i, j, p.size, p.size);
                self.sub_sector_create(p.session, &mut fill, s, &mut subs);
            }
        }
        let last = self.rec().last_sub_sector_id as usize;
        self.resize(EeAStarCmTable::PathSubSectors, last + 1);
        p.session.update(|w| {
            let store = w.areas_mut();
            for (&sid, &s) in &subs {
                let (loc, path_area_id) = store
                    .sub_mut(s)
                    .map(|sub| {
                        sub.rec.location = center_point(&sub.tiles);
                        (sub.rec.location, sub.rec.path_area_id)
                    })
                    .unwrap_or_default();
                self.set(EeAStarCmTable::PathSubSectors, sid as usize, s);
                let a = self.at(EeAStarCmTable::PathAreas, path_area_id as usize);
                if a == 0 {
                    continue;
                }
                let sector = self.rec().sector_at(loc.x, loc.y);
                let Some(sec_id) = store.sector(sector).map(|s| s.id) else { continue };
                if let Some(area) = store.path_record_mut(a) {
                    area.add_sector_id(sec_id);
                    let id = area.id;
                    if let Some(s) = store.sector_mut(sector) {
                        s.add_path_area_id(id);
                    }
                }
            }
        });
        self.link_sub_sector_grid(p.session, &fill);
    }
}

/// The link walks' view of the sub sectors: the id at a tile from the fill's grid (null: the manager's lookup).
struct GridView<'a> {
    r: &'a EeAStarCmRecord,
    fill: Option<&'a EeAStarFlood>,
}

impl crate::astar::sub_sector_links::Grid for GridView<'_> {
    fn id_at(&mut self, x: i32, y: i32) -> u16 {
        if let Some(fill) = self.fill {
            return fill.id_at(x, y) as u16;
        }
        let r = self.r;
        if (x as i32 as u32) >= r.width || (y as i32 as u32) >= r.height {
            return 0;
        }
        r.sub_sector_id_at(x as i32, y as i32)
    }
    fn present(&mut self, id: u16) -> bool {
        self.r.table_at(EeAStarCmTable::PathSubSectors, id as usize) != 0
    }
}

impl Cm {
    fn walk(&mut self, session: RegionOwner<'_>, fill: Option<&EeAStarFlood>, x0: i32, x1: i32, y0: i32, y1: i32) {
        let mut view = GridView { r: self.rec(), fill };
        let mut links = Vec::new();
        crate::astar::sub_sector_links::link_walk(&mut view, x0, x1, y0, y1, &mut links);
        session.update(|w| self.rec().apply_links(w.areas_mut(), &links));
    }
}

impl Cm {
    /// `LinkSubSectorGrid(fill)`: the fill's ids into the grid, then every neighbouring pair linked.
    fn link_sub_sector_grid(&mut self, session: RegionOwner<'_>, fill: &Fill) {
        let (w, h) = (self.rec().width, self.rec().height);
        self.rec_mut().set_grid(EeAStarCmGrid::SubSectorIds, Some((h * w) as usize));
        let (sx, sy) = fill.f.size();
        if let Some(ids) = self.rec_mut().sub_sector_ids.as_mut() {
            for x in 0..sx {
                for y in 0..sy {
                    ids[(w as usize) * x as usize + y as usize] = fill.id(x, y) as u16;
                }
            }
        }
        self.walk(session, Some(&fill.f), 0, sx, 0, sy);
    }
}

// ---- the scenario areas

impl Cm {
    /// `CreateScenarioAreas`: one rectangle area per scenario area with a rectangle (`ids` the scenario areas' ids).
    fn create_scenario_areas(&mut self, inputs: &[EeScenarioArea], ids: &[i32], p: &Pass<'_>) {
        let plan = manager::scenario_area_plan(inputs);
        if plan.is_empty() {
            return;
        }
        self.resize(EeAStarCmTable::RectangleAreas, 0);
        self.resize(EeAStarCmTable::RectangleAreas, plan.len() + 1);
        for e in &plan {
            let mut obj = Box::<objects::EeAStarRectObj>::default();
            let serial = self.new_serial();
            let scenario_area_id = ids.get(e.index as usize).copied().unwrap_or(0);
            let a = &mut obj.rec;
            a.num_land_tiles = 0;
            a.num_water_tiles = 0;
            a.num_space_tiles = 0;
            a.id = e.id;
            a.scenario_area_id = scenario_area_id;
            a.rect.top = e.top as i32;
            a.rect.bottom = e.bottom as i32;
            a.rect.left = e.left as i32;
            a.rect.right = e.right as i32;
            let mut tiles = Vec::new();
            for x in e.left..=e.right {
                for y in e.top..=e.bottom {
                    tiles.push(EePoint { x, y });
                }
            }
            // `Create`: the tiles and the hull (no bounds: the C++ did not update them here)
            let (area, tile_set) = (&mut obj.base.area, &mut obj.base.tiles);
            area.serial = serial;
            area.area_type = AREA_RECTANGLE;
            tile_set.set.create(&tiles);
            area_ops::update_hull_captured(&p.recording, area, tile_set, p.region);
            let h = objects::publish(p.session, AreaPayload::Rect(obj));
            // `AddRectangleArea`
            self.set(EeAStarCmTable::RectangleAreas, e.id as usize, h);
            self.rec().rect_update_continents(h);
            self.rec_mut().tables_mut().add_area(serial, h);
        }
    }
}

// ---- the continental chains

/// A graph run records search events through the world. Keep links and
/// counters local across the six searches so no live area borrow spans a note.
struct ContinentChains {
    order: Vec<u64>,
    vertices: BTreeMap<u64, ChainVertex>,
    next_ids: [u16; 7],
}

struct ChainVertex {
    generation: crate::ids::AreaId,
    id: i32,
    category: u8,
    center: EePoint,
    neighbors: Vec<u64>,
    counts: [u16; 7],
}

impl ContinentChains {
    fn read(areas: &objects::AreaTable, order: Vec<u64>, next_ids: [u16; 7]) -> Self {
        let mut pending = order.clone();
        let mut vertices = BTreeMap::new();
        while let Some(h) = pending.pop() {
            if h == 0 || vertices.contains_key(&h) {
                continue;
            }
            let Some(AreaPayload::Continent(c)) = areas.payload(h) else { continue };
            let generation = areas.id_of(h).expect("resolved continent");
            let center = c.base.area.hull_center;
            let neighbors = c.rec.lists().map_or_else(Vec::new, |l| l.neighbors().to_vec());
            pending.extend_from_slice(&neighbors);
            vertices.insert(
                h,
                ChainVertex {
                    generation,
                    id: c.rec.id as i32,
                    category: c.rec.category,
                    center: EePoint { x: center.x as i32, y: center.y as i32 },
                    neighbors,
                    counts: c.rec.counts,
                },
            );
        }
        Self { order, vertices, next_ids }
    }

    fn publish(self, areas: &mut objects::AreaTable) {
        for (h, node) in self.vertices {
            if areas.id_of(h) != Some(node.generation) {
                continue;
            }
            if let Some(AreaPayload::Continent(c)) = areas.payload_mut(h) {
                c.rec.counts = node.counts;
            }
        }
    }
}

impl ChainGraph for ContinentChains {
    fn count(&self) -> i32 {
        self.order.len() as i32
    }
    fn continent(&self, i: i32) -> usize {
        self.order[i as usize] as usize
    }
    fn category(&self, o: usize) -> u8 {
        self.vertices.get(&(o as u64)).map_or(0, |c| c.category)
    }
    fn id(&self, o: usize) -> i32 {
        self.vertices.get(&(o as u64)).map_or(0, |c| c.id)
    }
    fn chain_id(&self, o: usize, slot: flood::ChainSlot) -> u16 {
        self.vertices.get(&(o as u64)).map_or(0, |c| c.counts[slot.index()])
    }
    fn set_chain_id(&mut self, o: usize, slot: flood::ChainSlot, id: u16) {
        if let Some(node) = self.vertices.get_mut(&(o as u64)) {
            node.counts[slot.index()] = id;
        }
    }
    fn center(&self, o: usize) -> EePoint {
        self.vertices.get(&(o as u64)).map(|c| c.center).unwrap_or_default()
    }
    fn num_neighbors(&self, o: usize) -> u32 {
        self.vertices.get(&(o as u64)).map_or(0, |c| c.neighbors.len() as u32)
    }
    fn neighbor(&self, o: usize, i: u32) -> usize {
        self.vertices[&(o as u64)].neighbors[i as usize] as usize
    }
    fn next_chain_id(&mut self, slot: flood::ChainSlot) -> u16 {
        let next = &mut self.next_ids[slot.index()];
        *next = next.wrapping_add(1);
        *next
    }
}

impl Cm {
    fn number_chains(&mut self, session: RegionOwner<'_>, notes: &crate::astar::search_note::Notes) {
        let manager = self.rec();
        let order = manager.table(EeAStarCmTable::Continents).to_vec();
        let next_ids = manager.next_ids;
        let mut graph = session.inspect(|world| ContinentChains::read(world.areas(), order, next_ids));
        for kind in 1..=6 {
            flood::number_chains(kind, &mut graph, notes);
        }
        self.rec_mut().next_ids = graph.next_ids;
        session.update(|world| graph.publish(world.areas_mut()));
    }
}

// ---- the choke points

/// `EEAIChokeGetTileInfo`: the immutable part of a tile's classification.
/// The recorded forest query runs only after this borrow has ended.
fn choke_tile_info(
    world: &crate::World,
    tile: Option<TileView<'_>>,
    continent: u64,
) -> crate::astar::choke::EeChokeTileInfo {
    let mut info = crate::astar::choke::EeChokeTileInfo::default();
    let Some(tl) = tile else { return info };
    info.tile = true;
    if let Some(AreaPayload::Continent(c)) = world.areas().payload(continent) {
        info.category = c.rec.category;
        info.continent_serial = c.base.area.serial;
    }
    if matches!(info.category, CATEGORY_LAND | CATEGORY_CLIFF) {
        info.resource = crate::astar::world_view::tile_resource_kind_in(world, Some(tl)) != 0;
    }
    info
}

/// Forest handles must be resolved through the manager's ID table, including
/// slot zero for a missing forest.
fn choke_forest(
    areas: &objects::AreaTable,
    manager: &EeAStarCmRecord,
    handle: u64,
    info: &mut crate::astar::choke::EeChokeTileInfo,
) {
    let id = match areas.payload(handle) {
        Some(AreaPayload::Forest(f)) => f.rec.id,
        _ => 0,
    };
    let handle = manager.table_at(EeAStarCmTable::Forests, id as usize);
    if let Some(area) = areas.payload(handle).and_then(AreaPayload::area_base) {
        info.forest = true;
        info.forest_serial = area.area.serial;
        info.forest_tiles = area.tiles.set.size();
    }
}

impl Cm {
    /// `EEAIBuildChokePoints(map, passes)`: the tiles classified, smoothed, flood-filled into choke points.
    fn build_choke_points(&mut self, p: &Pass<'_>, passes: i32) {
        let size = p.size;
        let mut infos =
            vec![crate::astar::choke::EeChokeTileInfo::default(); (size.max(0) as usize) * (size.max(0) as usize)];
        let manager = self.rec();
        let mut terrain = Vec::new();
        for x in (0..size).rev() {
            let row = &mut infos[(x * size) as usize..((x + 1) * size) as usize];
            let by_grid = manager.continent_ids.is_some();
            if by_grid {
                p.session.inspect(|world| {
                    for y in (0..size).rev() {
                        let id = manager.grid_continent_id(x, y).unwrap_or(0);
                        let continent = manager.table_at(EeAStarCmTable::Continents, id as usize);
                        row[y as usize] = choke_tile_info(world, p.tile_in(world, x, y), continent);
                    }
                });
            } else {
                p.row(x, &mut terrain);
            }
            for y in (0..size).rev() {
                let info = &mut row[y as usize];
                if !by_grid {
                    // Fallback containment emits hull records. Keep them in
                    // order with each tile's forest query, outside the read.
                    if terrain[y as usize].is_none() {
                        continue;
                    }
                    let id = manager.continent_id_at(x, y);
                    let continent = manager.table_at(EeAStarCmTable::Continents, id as usize);
                    *info = p.session.inspect(|w| choke_tile_info(w, p.tile_in(w, x, y), continent));
                }
                if info.resource {
                    let forest = manager.area_at(crate::astar::cm_queries::CmArea::Forest, x, y);
                    p.session.inspect(|w| choke_forest(w.areas(), manager, forest, info));
                }
            }
        }
        let grids = crate::astar::choke::Grids::build(size, passes, &infos);
        self.choke_create(p, grids);
    }
}

impl Cm {
    /// `EEAIChokeCreate`: every flagged tile not yet in a choke point flood-filled into one.
    fn choke_create(&mut self, p: &Pass<'_>, grids: crate::astar::choke::Grids) {
        let size = p.size;
        let mut fill = Fill::new(EeAStarFloodKind::Choke, 9, p);
        fill.cb.view.choke = Some(Box::new(grids));
        let mut chokes = BTreeMap::new();
        fill.init(size, size);
        fill.corners(false);
        for x in (0..size).rev() {
            for y in (0..size).rev() {
                if fill.cb.view.choke.as_ref().and_then(|grids| grids.choke_tile(x * size + y)).is_none()
                    || fill.id(x, y) != 0
                {
                    continue;
                }
                fill.run(x, y, size, size);
                let number = fill.state().next_id;
                let tiles = fill.collect(number as u32);
                let mut obj = Box::<objects::EeAStarChokeObj>::default();
                obj.rec.index = number as i32;
                let bounds = create_area(&mut obj.base, AREA_CHOKE_POINT, &tiles, p);
                let serials: Vec<u32> = fill.f.unique_serials().iter().map(|&v| v as u32).collect();
                let continent_id = tiles.first().map(|t| self.rec().continent_id_at(t.x as i32, t.y as i32));
                let c = &mut obj.rec;
                c.add_area_serials(&serials, false);
                if let Some(cid) = continent_id {
                    c.continent_id = cid;
                }
                let continent = c.continent_id;
                let h = objects::publish(p.session, AreaPayload::Choke(obj));
                fill.finish(Some(bounds));
                chokes.insert(number, (h, continent));
                fill.state().next_id += 1;
            }
        }
        self.resize(EeAStarCmTable::ChokePoints, fill.state().next_id as usize);
        p.session.update(|world| {
            let store = world.areas_mut();
            for (index, (h, continent)) in chokes {
                let serial = self.new_serial();
                let Some(base) = store.payload_mut(h).and_then(AreaPayload::area_base_mut) else { continue };
                base.area.serial = serial;
                self.set(EeAStarCmTable::ChokePoints, index as usize, h);
                let c = self.at(EeAStarCmTable::Continents, continent as usize);
                if let Some(c) = store.continent_mut(c) {
                    c.rec.lists_mut().add_choke_point(index);
                }
                self.rec_mut().tables_mut().add_area(serial, h);
            }
        });
    }
}

struct Prune<'a> {
    cm: &'a mut EeAStarCmRecord,
    world: &'a mut crate::World,
    measurements: &'a mut super::area_continent::Measurements,
}

impl Prune<'_> {
    fn choke(&self, i: usize) -> u64 {
        self.cm.table_at(EeAStarCmTable::ChokePoints, i)
    }
    fn serials(&self, choke: usize) -> &[u32] {
        match self.world.areas().payload(self.choke(choke)) {
            Some(AreaPayload::Choke(obj)) => obj.rec.area_serials(),
            _ => &[],
        }
    }
}

impl PruneHost for Prune<'_> {
    fn choke_exists(&mut self, choke: usize) -> bool {
        self.choke(choke) != 0
    }
    fn area_count(&mut self, choke: usize) -> usize {
        self.serials(choke).len()
    }
    fn area(&mut self, choke: usize, k: usize) -> i32 {
        let a = self.cm.tables().area(self.serials(choke)[k]);
        if a == 0 {
            return -2;
        }
        let continents = &self.cm.tables().tables[EeAStarCmTable::Continents as usize];
        continents.iter().rposition(|&c| c == a).map_or(-1, |i| i as i32)
    }
    fn near(&mut self, edge: usize, choke: usize, k: Option<usize>) -> bool {
        let target = match k {
            None => self.choke(choke),
            Some(k) => self.cm.tables().area(self.serials(choke)[k]),
        };
        let c = self.cm.table_at(EeAStarCmTable::Continents, edge);
        let (a, b) = self.measurements.closest_points(self.world, c, target).1;
        let (dx, dy) = (a.x.wrapping_sub(b.x), a.y.wrapping_sub(b.y));
        dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) <= 1
    }
    fn remove(&mut self, choke: usize) {
        let h = self.choke(choke);
        let store = self.world.areas_mut();
        let serial = store.serial(h);
        store.free_by_handle(h);
        if let Some(serial) = serial {
            self.cm.tables_mut().remove_area(serial);
        }
        self.cm.tables_mut().tables[EeAStarCmTable::ChokePoints as usize][choke] = 0;
    }
}

impl Cm {
    /// Geometry and deletions are local to these two tables. No search
    /// callbacks run until pruning finishes.
    fn prune_choke_points(&mut self, session: RegionOwner<'_>) {
        let mut measurements = super::area_continent::Measurements::default();
        session.update(|world| {
            let cm = self.rec_mut();
            let categories: Vec<i32> = cm
                .table(EeAStarCmTable::Continents)
                .iter()
                .map(|&c| match world.areas().payload(c) {
                    Some(AreaPayload::Continent(obj)) => obj.rec.category as i32,
                    _ => -1,
                })
                .collect();
            let chokes = cm.table(EeAStarCmTable::ChokePoints).len();
            manager::prune_choke_points(&categories, chokes, &mut Prune { cm, world, measurements: &mut measurements });
        });
        measurements.commit();
    }
}

// ---- the deletes and the whole passes

impl EeAStarCmRecord {
    fn delete_continents(&mut self, areas: &mut objects::AreaTable) {
        cm_io::delete_table(areas, self, EeAStarCmTable::Continents);
        self.num_land_tiles = 0;
        self.num_water_tiles = 0;
        self.num_space_tiles = 0;
    }

    fn delete_path_sectors(&mut self, areas: &mut objects::AreaTable) {
        cm_io::delete_table(areas, self, EeAStarCmTable::PathSectors);
        self.sectors_deleted();
    }

    /// `Reset()`: every object deleted, the tables, lists and counters emptied (not the grids).
    fn reset(&mut self, areas: &mut objects::AreaTable) {
        self.tables_mut().sector_tiles.clear();
        for t in [EeAStarCmTable::ChokePoints, EeAStarCmTable::Forests, EeAStarCmTable::Hills] {
            cm_io::delete_table(areas, self, t);
        }
        self.delete_continents(areas);
        cm_io::delete_table(areas, self, EeAStarCmTable::RectangleAreas);
        cm_io::delete_table(areas, self, EeAStarCmTable::PathAreas);
        self.delete_path_sectors(areas);
        self.tables_mut().tables[EeAStarCmTable::PathSubSectors as usize].clear();
        self.reset_tables();
    }

    fn free_grids(&mut self) {
        for g in [
            EeAStarCmGrid::TileFlags,
            EeAStarCmGrid::ContinentIds,
            EeAStarCmGrid::TileValues,
            EeAStarCmGrid::SubSectorIds,
        ] {
            self.set_grid(g, None);
        }
    }

    /// `Shutdown()` of the manager: `Reset`, then the four grids freed.
    pub fn shutdown(&mut self, areas: &mut objects::AreaTable) {
        self.reset(areas);
        self.free_grids();
    }

    /// `AddSectorTiles(tiles)`: sorted and unique, then each (from the last) queued under its path sector's id.
    pub fn add_sector_tiles_in(&mut self, areas: &objects::AreaTable, tiles: &[EeHullPoint]) {
        let mut list = tiles.to_vec();
        list.sort_by(crate::astar::cm::point_cmp);
        list.dedup();
        for &t in list.iter().rev() {
            let s = self.sector_at(t.x, t.y);
            if let Some(id) = areas.sector(s).map(|sec| sec.id) {
                self.tables_mut().add_sector_tile(id, t);
            }
        }
    }

    /// `AddSectorTiles(tiles)`: sorted and unique, then each (from the last) queued under its path sector's id.
    pub fn add_sector_tiles(&mut self, tiles: &[EeHullPoint]) {
        crate::astar::world_view::read_world(|world| self.add_sector_tiles_in(world.areas(), tiles));
    }
}

fn pass(session: RegionOwner<'_>, map: u64) -> Option<Pass<'_>> {
    if map == 0 {
        return None;
    }
    session.inspect(|owner| {
        let world = crate::world::WorldView::from_world(owner)?;
        let published = world.rts().get().mMap as usize as u64;
        let m = owner.map_by_handle(published)?;
        let r = &m.rts;
        let region = world.influence_table().map_or(0, |(_, size)| size);
        let keep_continent_ids = r.mL195610 >= 0x4b || world.num_players() >= 5 || world.population_limit() >= 1000;
        Some(Pass {
            session,
            recording: owner.shared.recording.clone(),
            handle: map,
            published,
            size: m.size() as i32,
            region,
            keep_continent_ids,
            edges: EeMapEdges { sum_low: r.mL195608 as i32, half: r.mL195610 as i32, sum_high: r.mL19560C as i32 },
            step: r.mF1955F4,
        })
    })
}

/// `Clear(map)` of the registered manager: clearing, reset, the grids freed, the continents and hills of the map
/// made.
///
/// # Safety
/// `map` a live `EEMap*`; the world readable; no reference to the registered record lives across the call (the
/// fills' views read it).
pub fn clear(owner: &dyn crate::world::game_hooks::GameWorld, map: u64) {
    let session = RegionOwner(owner);
    let Some(mut cm) = Cm::for_session(session) else { return };
    let r = cm.rec_mut();
    r.clearing = true;
    session.update(|w| r.shutdown(w.areas_mut()));
    let Some(p) = pass(session, map) else { return };
    let categories = cm.create_continents(&p);
    cm.create_hills(&p, &categories);
}

/// `BuildRegions(map)` of the registered manager after `Clear`: the tile values, path areas and sectors, choke
/// points, region ids, scenario areas (`scenario`, `scenario_ids`: the scenario manager's areas) and the six chain
/// kinds; the work grids freed (the continent ids kept outside small games).
///
/// # Safety
/// As [`clear`].
pub fn build_regions(
    owner: &dyn crate::world::game_hooks::GameWorld,
    map: u64,
    scenario: &[EeScenarioArea],
    scenario_ids: &[i32],
) {
    let session = RegionOwner(owner);
    let Some(mut cm) = Cm::for_session(session) else { return };
    let Some(p) = pass(session, map) else { return };
    {
        let rec = cm.rec_mut();
        let n = (rec.height * rec.width) as usize;
        rec.set_grid(EeAStarCmGrid::TileValues, Some(n));
    }
    cm.rec_mut().update_tile_values(session, true);
    cm.create_path_areas(&p);
    // `Build(map)`: the choke points, then the pruning
    cm.build_choke_points(&p, crate::astar::sectors::choke_passes(p.edges.half));
    cm.prune_choke_points(p.session);
    cm.rec_mut().update_tile_values(session, false);
    for kind in [PATH_WATER_BODY, PATH_LAND_MASS, PATH_SPACE_REGION, PATH_NON_SPACE] {
        cm.create_path_area_kind(&p, kind);
    }
    if !scenario.is_empty() {
        cm.create_scenario_areas(scenario, scenario_ids, &p);
    }
    cm.number_chains(p.session, &crate::astar::search_note::Notes::new(p.recording.clone()));
    cm.rec().capture(CNTB, &p.recording);
    let rec = cm.rec_mut();
    rec.set_grid(EeAStarCmGrid::TileValues, None);
    if !p.keep_continent_ids {
        rec.set_grid(EeAStarCmGrid::ContinentIds, None);
    }
    rec.set_grid(EeAStarCmGrid::SubSectorIds, None);
    rec.checksum = 0;
    rec.clearing = false;
}

/// `Rebuild()`: the sub sectors of the first pending sector made again, linked, the path areas of its changed
/// tiles repaired, the new sub sectors filed; whether no sector is left pending.
///
/// # Safety
/// As [`clear`].
pub fn rebuild(owner: &dyn crate::world::game_hooks::GameWorld, map: u64) -> bool {
    let session = RegionOwner(owner);
    let Some(mut cm) = Cm::for_session(session) else { return true };
    let Some(p) = pass(session, map) else { return cm.rec().tables().sector_tiles.is_empty() };
    let mut fill = Fill::new(EeAStarFloodKind::PathSector, 0xf, &p);
    let mut new_subs: BTreeMap<u16, u64> = BTreeMap::new();
    let mut tiles: BTreeMap<u16, Vec<EeHullPoint>> = BTreeMap::new();
    let mut subs: Vec<u64> = Vec::new();
    fill.corners(true);
    fill.state().sector.classify_tiles = true;
    if let Some(first) = cm.rec().tables().sector_tiles.first() {
        tiles.entry(first.id).or_default().extend_from_slice(&first.tiles);
    }
    // the bounds (U2DRectangle's Extend from (0, 0, 0, 0))
    let (mut top, mut left, mut bottom, mut right): (i32, i32, i32, i32) = (0, 0, 0, 0);
    if tiles.is_empty() {
        bottom = p.size as i32;
        right = p.size as i32;
    } else {
        for &id in tiles.keys() {
            let s = cm.at(EeAStarCmTable::PathSectors, id as usize);
            session.update(|w| {
                let areas = w.areas_mut();
                cm.rec_mut().remove_sub_sectors(areas, s);
                cm_queries::remove_sector_tiles_in(areas, cm.rec_mut(), s);
            });
            let b = sector_rect(p.session, s);
            for (px, py) in [(b.left, b.top), (b.right, b.bottom)] {
                left = left.min(px);
                right = right.max(px);
                top = top.min(py);
                bottom = bottom.max(py);
            }
        }
    }
    fill.state().sector.tile_bounds =
        AStarRect { bottom: bottom as i32, left: left as i32, right: right as i32, top: top as i32 };
    fill.init(p.size, p.size);
    let mut row = Vec::new();
    for &id in tiles.keys() {
        // A fill can switch the active sector. Its immutable rectangle
        // governs both subsequent loop tests until the next switch.
        let mut bounds = sector_rect(p.session, cm.at(EeAStarCmTable::PathSectors, id as usize));
        let mut x = bounds.right;
        while x >= bounds.left {
            p.row(x as i32, &mut row);
            let mut y = bounds.bottom;
            while y >= bounds.top {
                if fill.id(x as i32, y as i32) == 0 && row.get(y as usize).is_some_and(Option::is_some) {
                    let s = cm.rec().sector_at(x, y);
                    bounds = sector_rect(p.session, s);
                    fill.state().sector.sector_bounds = bounds;
                    fill.run(x as i32, y as i32, p.size, p.size);
                    cm.sub_sector_create(p.session, &mut fill, s, &mut new_subs);
                }
                y -= 1;
            }
            x -= 1;
        }
    }
    let last = cm.rec().last_sub_sector_id as usize;
    if cm.rec().tables().tables[EeAStarCmTable::PathSubSectors as usize].len() <= last {
        cm.resize(EeAStarCmTable::PathSubSectors, last + 1);
    }
    session.update(|w| {
        let areas = w.areas_mut();
        for (&sid, &s) in &new_subs {
            if let Some(sub) = areas.sub_mut(s) {
                sub.rec.location = center_point(&sub.tiles);
                sub.rec.is_stale = true;
            }
            cm.set(EeAStarCmTable::PathSubSectors, sid as usize, s);
            subs.push(s);
        }
    });
    cm.relink_sub_sectors(&p, &tiles, &subs);
    cm.rec_mut().state = 2;
    let stale = fill.f.stale().to_vec();
    for t in stale.iter().rev() {
        cm_queries::repair_path_area(session, cm.rec_mut(), t.x as i32, t.y as i32);
    }
    drop(fill);
    for &s in subs.iter().rev() {
        let loc = session.update(|w| {
            w.areas_mut()
                .sub_mut(s)
                .map(|sub| {
                    sub.rec.is_stale = true;
                    sub.rec.location
                })
                .unwrap_or_default()
        });
        // Containment and the CNTQ record observe the stale subsector.
        let a = cm.rec().area_at(crate::astar::cm_queries::CmArea::PathArea, loc.x, loc.y);
        session.update(|w| {
            let areas = w.areas_mut();
            let area_id = areas.path_record_mut(a).map(|ar| ar.id);
            if let Some(area_id) = area_id {
                let sector = cm.rec().sector_at(loc.x, loc.y);
                if let Some(sec) = areas.sector_mut(sector) {
                    sec.add_path_area_id(area_id);
                    let sec_id = sec.id;
                    if let Some(path) = areas.path_record_mut(a) {
                        path.add_sector_id(sec_id);
                    }
                }
            }
            if let Some(sub) = areas.sub_mut(s) {
                if let Some(id) = area_id {
                    sub.rec.path_area_id = id;
                }
                sub.rec.is_stale = false;
            }
        });
    }
    let rec = cm.rec_mut();
    rec.state = 0;
    rec.checksum = 0;
    rec.capture(CNTR, &p.recording);
    rec.tables().sector_tiles.is_empty()
}

impl Cm {
    /// `RelinkSubSectors(sectors, subs)`: the new sub sectors into the id grid, then every pending sector's tiles (grown
    /// by one) linked again through the manager's lookup.
    fn relink_sub_sectors(&mut self, p: &Pass<'_>, sectors: &BTreeMap<u16, Vec<EeHullPoint>>, subs: &[u64]) {
        p.session.inspect(|w| {
            let rec = self.rec_mut();
            let width = rec.width as usize;
            let Some(ids) = rec.sub_sector_ids.as_mut() else { return };
            for &s in subs.iter().rev() {
                let Some(sub) = w.areas().sub_object(s) else { continue };
                let mut points = Vec::new();
                sub.tiles.set.points(crate::astar::sparse::PointList::All(1), &mut points);
                for t in points.iter().rev() {
                    ids[t.x as usize * width + t.y as usize] = sub.rec.id;
                }
            }
        });
        for &id in sectors.keys() {
            let s = self.at(EeAStarCmTable::PathSectors, id as usize);
            let b = sector_rect(p.session, s);
            let size = p.size as i32;
            let end_x = (b.right + 2).min(size);
            let end_y = (b.bottom + 2).min(size);
            let x = if b.left - 1 < 1 { 0 } else { b.left - 1 };
            let y = if b.top - 1 < 1 { 0 } else { b.top - 1 };
            self.walk(p.session, None, x as i32, end_x as i32, y as i32, end_y as i32);
        }
    }
}

/// Remove a town or herd from the continent manager before erasing its list entry.
#[cfg(not(test))]
pub fn unregister_player_area_in(owner: &dyn crate::world::game_hooks::GameWorld, handle: u64) {
    let session = RegionOwner(owner);
    let mut cm = Cm::for_session(session).expect("live continent manager");
    session.inspect(|world| cm.rec_mut().remove_object_area_in(world, handle));
}

/// Update the registered forest after the departing tree has stopped supplying wood.
#[cfg(not(test))]
pub(crate) fn remove_player_forest_tile(unit: u64) {
    let mut cm = Cm::registered().expect("live continent manager");
    cm_queries::remove_forest_tile(cm.rec_mut(), unit);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fill_publishes_into_its_supplied_session() {
        struct Isolated;
        impl crate::world::game_hooks::GameWorld for Isolated {
            fn read(&self, _: &'static std::panic::Location<'static>, _: &mut dyn FnMut(&crate::World)) {
                panic!("publishing a completed fill only needs a single write");
            }
            fn write(&self, _: &'static std::panic::Location<'static>, edit: &mut dyn FnMut(&mut crate::World)) {
                let mut world = crate::World::new();
                edit(&mut world);
                // The first area in this isolated world must have been the supplied hill.
                assert_eq!(world.areas().len(), 1);
            }
        }
        let handle = objects::publish(RegionOwner(&Isolated), AreaPayload::Hill(Default::default()));
        assert_ne!(handle, 0);
    }

    #[test]
    fn subsector_center_breaks_distance_ties_in_sparse_column_order() {
        let mut tiles = crate::astar::ffi::EeSparseArray::default();
        assert_eq!(center_point(&tiles), EeHullPoint::default());
        tiles.set.create(&[EePoint { x: 2, y: 1 }, EePoint { x: 4, y: 1 }]);
        assert_eq!(center_point(&tiles), EeHullPoint::new(4, 1));
    }

    #[test]
    fn filled_areas_keep_id_order_for_serials_and_continent_lists() {
        let mut record = EeAStarCmRecord::new();
        record.last_serial = 20;
        let mut cm = Cm(NonNull::from(&mut record));
        let land = objects::publish(RegionOwner(&Fixture), AreaPayload::Continent(Default::default()));
        let second = objects::publish(RegionOwner(&Fixture), AreaPayload::Hill(Default::default()));
        let first = objects::publish(RegionOwner(&Fixture), AreaPayload::Hill(Default::default()));
        cm.resize(EeAStarCmTable::Continents, 2);
        cm.set(EeAStarCmTable::Continents, 1, land);
        cm.resize(EeAStarCmTable::Hills, 4);
        RegionOwner(&Fixture).update(|w| {
            cm.register_areas(
                w.areas_mut(),
                BTreeMap::from([(3, (second, 1)), (1, (first, 1))]),
                EeAStarCmTable::Hills,
                EeAStarContinentList::Hills,
            )
        });
        assert_eq!(cm.rec().table(EeAStarCmTable::Hills), &[0, first, 0, second]);
        for (serial, handle) in [(21, first), (22, second)] {
            assert_eq!(cm.rec().tables().area(serial), handle);
            assert_eq!(objects::with_area(handle, |a, _| a.serial), Some(serial));
        }
        let ids = objects::with_continent(land, |c| c.lists().unwrap().ids(EeAStarContinentList::Hills).to_vec());
        assert_eq!(ids, Some(vec![1, 3]));
        for handle in [first, second, land] {
            objects::free_object(handle);
        }
    }

    #[test]
    fn a_fill_reads_the_published_map_row_even_when_a_new_map_is_staged() {
        let mut owner = crate::World::new();
        let mut map = Box::new(crate::world::Map::new(1.));
        map.rts.mSize = 2;
        map.rts.mU19561C = 2;
        map.reserve_tiles(4);
        map.reset_grid(4);
        let (index, _) = map.take_next_tile(-0.5).unwrap();
        map.set_grid_slot(0, 1, Some(index));
        map.tile_mut(0, 1).unwrap().set_terrain_type(3);
        let published = owner.install_map(map);
        let handle = owner.install_map(Box::new(crate::world::Map::new(1.)));
        let pass = Pass {
            session: RegionOwner(&Fixture),
            recording: owner.shared.recording.clone(),
            handle,
            published,
            size: 2,
            region: 0,
            keep_continent_ids: false,
            edges: Default::default(),
            step: 1.,
        };
        let mut row = Vec::new();
        pass.row_in(&owner, 0, &mut row);
        assert!(row[0].is_none());
        let cell = row[1].unwrap();
        assert_eq!((cell.kind, cell.height), (3, -0.5));
        assert!(pass.tile_in(&owner, 0, 1).is_some());
        owner.map_by_handle_mut(published).unwrap().tile_mut(0, 1).unwrap().set_height(1.);
        pass.row_in(&owner, 0, &mut row);
        assert_eq!(row[1].unwrap().height, 1.);
        owner.remove_map(published).unwrap();
        pass.row_in(&owner, 0, &mut row);
        assert!(row.iter().all(Option::is_none));
        assert!(pass.tile_in(&owner, 0, 1).is_none());
    }

    #[test]
    fn choke_facts_use_the_continent_and_the_forest_registered_for_its_id() {
        let mut world = crate::World::new();
        let mut manager = EeAStarCmRecord::new();
        let areas = world.areas_mut();
        let (_, land) = areas.alloc(EeAStarCmTable::Continents);
        let Some(AreaPayload::Continent(c)) = areas.payload_mut(land) else { panic!() };
        c.rec.category = CATEGORY_LAND;
        c.base.area.serial = 27;
        let (_, source) = areas.alloc(EeAStarCmTable::Forests);
        let Some(AreaPayload::Forest(f)) = areas.payload_mut(source) else { panic!() };
        f.rec.id = 1;
        let (_, mapped) = areas.alloc(EeAStarCmTable::Forests);
        let Some(AreaPayload::Forest(f)) = areas.payload_mut(mapped) else { panic!() };
        f.base.area.serial = 42;
        f.base.tiles.set.create(&[EePoint { x: 1, y: 2 }]);
        manager.tables_mut().tables[EeAStarCmTable::Forests as usize] = vec![0, mapped];
        assert!(!choke_tile_info(&world, None, land).tile);
        let tile = crate::world::map::Tile::default();
        let mut info = choke_tile_info(&world, Some(TileView::from_tile(&tile)), land);
        assert_eq!((info.tile, info.category, info.continent_serial, info.resource), (true, CATEGORY_LAND, 27, false));
        choke_forest(world.areas(), &manager, 0, &mut info);
        assert!(!info.forest);
        choke_forest(world.areas(), &manager, source, &mut info);
        assert_eq!((info.forest, info.forest_serial, info.forest_tiles), (true, 42, 1));
    }

    #[test]
    fn chain_projection_keeps_table_order_and_rejects_a_recycled_continent() {
        let mut areas = objects::AreaTable::new();
        let (first_id, first) = areas.alloc(EeAStarCmTable::Continents);
        let (_, second) = areas.alloc(EeAStarCmTable::Continents);
        let (_, last) = areas.alloc(EeAStarCmTable::Continents);
        for (id, handle, links) in [(1, first, vec![second]), (2, second, vec![first]), (3, last, vec![])] {
            let Some(AreaPayload::Continent(c)) = areas.payload_mut(handle) else { panic!() };
            c.rec.category = CATEGORY_LAND;
            c.rec.id = id;
            *c.rec.lists_mut().neighbors_mut() = links;
        }
        let mut graph = ContinentChains::read(&areas, vec![0, first, second, last], [0; 7]);
        for kind in 1..=6 {
            flood::number_chains(kind, &mut graph, &Default::default());
        }
        assert_eq!(graph.next_ids, [0, 2, 2, 2, 2, 2, 2]);
        assert!(areas.free(first_id));
        let (replacement_id, replacement) = areas.alloc(EeAStarCmTable::Continents);
        assert_ne!(replacement_id, first_id);
        graph.publish(&mut areas);
        for (handle, count) in [(second, 2), (last, 1), (replacement, 0)] {
            let Some(AreaPayload::Continent(c)) = areas.payload(handle) else { panic!() };
            assert_eq!(c.rec.counts[1..], [count; 6]);
        }
    }

    #[test]
    fn the_sector_tiles_are_sorted_and_unique_before_they_are_queued() {
        let mut v =
            vec![EeHullPoint::new(2, 1), EeHullPoint::new(1, 1), EeHullPoint::new(2, 1), EeHullPoint::new(0, 0)];
        v.sort_by(crate::astar::cm::point_cmp);
        v.dedup();
        // lower y first, then the larger x (U2DPoint's operator<)
        assert_eq!(v, vec![EeHullPoint::new(0, 0), EeHullPoint::new(2, 1), EeHullPoint::new(1, 1)]);
    }

    #[test]
    fn a_map_edge_test_reads_the_three_lines() {
        assert_eq!(AREA_CONTINENT, 1);
        assert_eq!(CNTB.to_le_bytes(), *b"CNTB");
        assert_eq!(CNTR.to_le_bytes(), *b"CNTR");
    }
}
