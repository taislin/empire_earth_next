//! The path manager's host operations that read the world (`EEPathManagerHost` and `EEPathBoundedHost` of
//! EEPathManager.cpp, AI Thread cluster round 6): the units' ids, tiles, players and classes through the world
//! views (`crate::world`), the continent manager's sub sectors from its record, the searches' views, the blocked
//! tiles of a sea walker and the capture records. Game-owned terrain
//! lookups use the typed callbacks installed with the path manager.

use crate::astar::cm::{EeAStarCmRecord, EeAStarCmTable};
use crate::astar::continent_grid::EePoint;
use crate::astar::graph_search::{
    EE_PATH_GRAPH_ENDS, EE_PATH_GRAPH_OBJECT, EE_PATH_GRAPH_REVS_WORLD, EE_PATH_SS_INFO, EE_PATH_SS_IS_NEIGHBOR,
    EE_PATH_SS_NEIGHBOR,
};
use crate::astar::path_search::{
    EE_PATH_BLOCKED_TILES, EE_PATH_GOAL_UNIT, EE_PATH_UNIT_TILES, EE_PATH_VIEW_FREE, EE_PATH_VIEW_NEW,
};
use crate::astar::pm::*;
use crate::astar::pm_bounded::{
    EE_PATH_CAPTURE_ACTIVE, EE_PATH_CAPTURE_COMMIT, EE_PATH_MAP_SIZE, EE_PATH_UNIT_LOCATION, EE_PATH_UNIT_TILE,
};
use crate::astar::world_view::read_world;
use crate::world::UnitView;

/// `kMovementSea`
const MOVEMENT_SEA: u8 = 4;
/// `kUnitCategory*`: the walkers below the water, a naval building
const CATEGORY_SUBMERGED_NAVAL: u64 = 0xa;
const CATEGORY_NAVAL_BUILDING: u64 = 0x15;
const CATEGORY_SEA_ANIMAL: u64 = 0x1b;
/// `EEUnitClass::IsTransport`'s categories
const TRANSPORT_CATEGORIES: [u64; 5] = [0x10, 0x11, 0x12, 0x21, 0x1d];

fn cm_table(t: EeAStarCmTable) -> &'static [u64] {
    match crate::astar::world_view::cm() {
        Some(r) => &r.tables().tables[t as usize],
        None => &[],
    }
}

/// `U2DPoint<long>::DistanceTo`: the root of the squared distance, truncated.
pub(crate) fn tile_distance(from: (i64, i64), to: (i64, i64)) -> i64 {
    let dx = (from.0 - to.0) as i32;
    let dy = (from.1 - to.1) as i32;
    let d = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
    (d as f32).sqrt() as i64
}

/// The submerged walkers' kind (`IsAirCategory`).
fn submerged(category: u64) -> bool {
    category == CATEGORY_SUBMERGED_NAVAL || category == CATEGORY_SEA_ANIMAL
}

/// A contact of a sea walker as `EEAIPathBlockerCollector` tests it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Contact {
    pub handle: u64,
    pub velocity: f32,
    pub domains: u8,
    pub category: u64,
    pub active_group: u64,
    pub air_traffic_type: i64,
    pub sphere: f32,
    pub push_immune_until: u64,
}

/// `EEAIPathBlockerCollector::Add` up to its tile pass: whether the contact's tiles are looked at for `walker`
/// (its handle, group, naval kind).
pub(crate) fn blocks(c: &Contact, walker: u64, walker_group: u64, naval: bool) -> bool {
    if c.velocity != 0.0 || c.domains & MOVEMENT_SEA == 0 || c.handle == walker {
        return false;
    }
    if submerged(c.category) != naval {
        return false;
    }
    walker_group == 0
        || walker_group != c.active_group
        || (c.category == CATEGORY_NAVAL_BUILDING && c.air_traffic_type != 0)
}

/// `AddTiles`' size test: at least as big as the walker, or immune to pushes now.
pub(crate) fn big_enough(c: &Contact, walker_sphere: f32, game_time: u64) -> bool {
    c.sphere >= walker_sphere || c.push_immune_until > game_time
}

/// `AddTiles`' tile pass: the contact's tiles, last first, but the goal and the walker's own blocked tiles.
pub(crate) fn new_blocked(tiles: &[(i64, i64)], goal: (i64, i64), blocked: &[(i64, i64)], out: &mut Vec<(i64, i64)>) {
    for &t in tiles.iter().rev() {
        if t != goal && !blocked.contains(&t) {
            out.push(t);
        }
    }
}

fn contact_of(world: &crate::World, u: &UnitView<'_>) -> Contact {
    let c = u.class_in(world);
    let f = c.map(|c| &c.unit_class().fields);
    let complex = u.complex_fields();
    Contact {
        handle: u.handle(),
        velocity: complex.mVelocity,
        domains: f.map_or(0, |f| f.mDomains),
        category: c.map_or(0, |c| c.category()),
        active_group: u.active_group_handle(),
        air_traffic_type: f.map_or(0, |f| f.mAirTrafficType as i64),
        sphere: f.map_or(0.0, |f| f.mInnerCollisionSphere),
        push_immune_until: complex.mPushImmuneUntil as u64,
    }
}

/// `EEGetUnitTiles(unit, tiles, margin)` with an empty list, its UUNT note as the C++ call made it.
#[cfg(not(test))]
fn unit_tiles(unit: u64, margin: f32) -> Vec<(i64, i64)> {
    use crate::units::uu_note::Note;
    let n = Note::begin(53);
    let mut tiles: Vec<crate::units::uu_tiles::Tile> = Vec::new();
    n.u(unit).f(margin).t(&tiles);
    crate::units::uu_world::unit_tiles(&mut crate::units::uu_host::Game, unit, &mut tiles, margin);
    n.t(&tiles);
    tiles.iter().map(|t| (i64::from(t[0]), i64::from(t[1]))).collect()
}

#[cfg(test)]
fn unit_tiles(_unit: u64, _margin: f32) -> Vec<(i64, i64)> {
    Vec::new()
}

fn tiles_payload(tiles: &[(i64, i64)]) -> crate::astar::pm::PathPayload {
    crate::astar::pm::PathPayload::Tiles(tiles.iter().map(|&(x, y)| EePoint { x: x as i32, y: y as i32 }).collect())
}

/// Filter the walker's contacts in one World snapshot, preserving contact
/// order. Collecting their actual footprints invokes the unit host later.
fn blocked_tiles(handle: u64, goal: (i64, i64), wide: bool, game_time: u32) -> Option<Vec<(i64, i64)>> {
    let (mut blocked, contacts) = read_world(|world| {
        let walker = UnitView::from_world_handle(world, handle)?;
        let wc = walker.class_in(world);
        let mut contacts = Vec::new();
        if let Some(class) = wc.filter(|c| c.unit_class().fields.mDomains & MOVEMENT_SEA != 0) {
            let naval = submerged(class.category());
            let sphere = class.unit_class().fields.mInnerCollisionSphere;
            let group = walker.active_group_handle();
            for h in walker.contacts_in(world).1 {
                let Some(u) = UnitView::from_world_handle(world, h) else { continue };
                let c = contact_of(world, &u);
                if blocks(&c, handle, group, naval) && big_enough(&c, sphere, u64::from(game_time)) {
                    contacts.push(h);
                }
            }
        }
        Some((walker.bounded_path_tiles(), contacts))
    })?;
    let margin = if wide { 2.0 } else { 1.0 };
    let mut found = Vec::new();
    for h in contacts {
        new_blocked(&unit_tiles(h, margin), goal, &blocked, &mut found);
    }
    blocked.extend(found);
    Some(blocked)
}

fn can_move_on_terrain(world: &crate::World, u: &UnitView<'_>, terrain: i32) -> bool {
    let Some(c) = u.class_in(world) else { return false };
    let stats = u.stats().map(|s| &s.upgrade().fields);
    crate::units::cls_answers::can_move_on_terrain(&c.unit_class().fields, stats, terrain)
}

/// The manager's `GetContinentAt(x, y)`: the continent object, 0 for none.
fn continent_at(r: &EeAStarCmRecord, x: i64, y: i64) -> u64 {
    match r.continent_id_at(x as i32, y as i32) {
        0 => 0,
        id => r.tables().tables[EeAStarCmTable::Continents as usize].get(id as usize).copied().unwrap_or(0),
    }
}

/// The manager's `GetPathSubSectorAt(x, y)`: 0 for none.
pub(crate) fn sub_sector_at(record: Option<&EeAStarCmRecord>, x: i64, y: i64) -> u64 {
    let Some(r) = record else { return 0 };
    match r.sub_sector_id_at(x as i32, y as i32) {
        0 => 0,
        id => r.tables().tables[EeAStarCmTable::PathSubSectors as usize].get(id as usize).copied().unwrap_or(0),
    }
}

/// `EEGraphObjectOf` / `EESubSectorOf`: sub sector `id`, 0 for none.
fn sub_sector(id: i64) -> u64 {
    let table = cm_table(EeAStarCmTable::PathSubSectors);
    if id < 0 || id as usize >= table.len() {
        0
    } else {
        table[id as usize]
    }
}

/// Pure map and unit queries. The caller borrows the world once per query.
/// No callbacks, changes to path queues or capture writes are allowed here.
enum Query {
    Map,
    MapSize,
    Location,
    Tile,
    Player,
    PathType,
    SectorInfo,
    Neighbor,
    IsNeighbor,
    GraphEnds([u64; 2]),
    GraphRevs(u64),
    PathRevs(bool),
    Waypoints,
    WaypointPoints,
    GoalTile,
}
impl Query {
    fn run(self, world: &crate::World, io: &mut EePathIo) -> Option<i64> {
        let h = io.h[0];
        let unit = || UnitView::from_world_handle(world, h);
        let areas = world.areas();
        match self {
            Query::Map => return Some(world.map().map_or(0, |m| m.as_handle() as i64)),
            Query::MapSize => return Some(if io.h[1] == 0 { 0 } else { world.map().map_or(0, |m| m.size()) }),
            Query::Location => {
                let p = unit()?.location_in(world);
                io.i[0] = i64::from(p[0].to_bits());
                io.i[1] = i64::from(p[1].to_bits());
            }
            Query::Tile => {
                (io.i[0], io.i[1]) = unit()?.tile_xy();
            }
            Query::Player => return Some(unit().and_then(|u| u.player_in(world)).map_or(0, |p| i64::from(p.id()))),
            Query::PathType => {
                let u = unit()?;
                return Some(if can_move_on_terrain(world, &u, 1) {
                    2
                } else if can_move_on_terrain(world, &u, 0xc) {
                    0x10
                } else {
                    1
                });
            }
            Query::PathRevs(same_continent) => {
                let (from, to) = ((io.i[0], io.i[1]), (io.i[2], io.i[3]));
                let u = unit()?;
                io.i[0] = tile_distance(from, to);
                io.i[1] = i64::from(can_move_on_terrain(world, &u, 0) && can_move_on_terrain(world, &u, 1));
                io.i[2] = i64::from(same_continent);
            }
            Query::SectorInfo => {
                if let Some(s) = areas.sub(h) {
                    let c = areas.sector(s.sector).map(|r| r.center).unwrap_or_default();
                    io.i[0] = i64::from(s.id);
                    io.i[1] = s.kind as i64;
                    io.i[2] = s.lists.neighbors.len() as i64;
                    io.i[3] = i64::from(c.x);
                    io.i[4] = i64::from(c.y);
                    io.i[5] = s.lists.links.len() as i64;
                    io.i[6] = s.sector as i64;
                }
            }
            Query::Neighbor => {
                return Some(
                    areas.sub(h).and_then(|s| s.lists.neighbors.get(io.i[0] as usize)).copied().unwrap_or(0) as i64
                )
            }
            Query::IsNeighbor => {
                return Some(i64::from(areas.sub(h).is_some_and(|s| s.lists.neighbors.contains(&io.h[1]))))
            }
            Query::GraphEnds(handles) => {
                for (k, handle) in handles.into_iter().enumerate() {
                    let sub = areas.sub(handle);
                    let c = sub.and_then(|s| areas.sector(s.sector)).map(|r| r.center).unwrap_or_default();
                    io.h[k] = handle;
                    io.i[4 + 2 * k] = i64::from(c.x);
                    io.i[5 + 2 * k] = i64::from(c.y);
                    io.i[8 + k] = sub.map_or(0, |s| i64::from(s.id));
                }
            }
            Query::GraphRevs(s) => {
                let (from, to) = ((io.i[0], io.i[1]), (io.i[2], io.i[3]));
                io.i[0] = tile_distance(from, to);
                io.i[1] = areas.sub(s).map_or(0, |sr| sr.kind as i64);
                io.i[2] = match unit() {
                    Some(u)
                        if u.player_in(world).is_some_and(|p| p.has_computer_player())
                            && u.complex_fields().mIsCitizen =>
                    {
                        i64::from(u.id())
                    }
                    _ => i64::from(u32::MAX),
                };
            }
            Query::Waypoints | Query::WaypointPoints => {
                let list = world.units().get_by_handle(h).and_then(|u| u.waypoints.as_deref());
                if matches!(self, Query::Waypoints) {
                    return Some(list.map_or(0, |l| l.len()) as i64);
                }
                let pts = list
                    .map(|l| {
                        l.locations()
                            .iter()
                            .map(|p| crate::astar::path_splice::EePathPoint { x: p[0], y: p[1], z: p[2] })
                            .collect()
                    })
                    .unwrap_or_default();
                io.payload = PathPayload::Points(pts);
            }
            Query::GoalTile => {
                let Some(at) = auto_waypoint(world, &unit()?) else { return Some(0) };
                io.i[0] = i64::from(at[0] as i32);
                io.i[1] = i64::from(at[1] as i32);
                return Some(1);
            }
        }
        Some(0)
    }
}

/// The unit id of a handle (`EEUnitHandleID`): reported once when the unit has none.
fn unit_id(h: u64) -> i64 {
    let id = crate::astar::world_view::read_unit(h, |u| u.rts.mUnitID).unwrap_or(u32::MAX);
    if id == u32::MAX {
        let reported = crate::astar::world_view::write_world(|world| {
            std::mem::replace(&mut world.reported_missing_path_unit, true)
        });
        if !reported {
            eprintln!("EE-HANDLE: a handle to a unit without an id ({h:#x}): it resolves to nothing");
        }
    }
    i64::from(id)
}

#[cfg(not(test))]
fn resolve(id: u32) -> u64 {
    if id == u32::MAX {
        0
    } else {
        // a node holds a reference: a unit it invalidated but has not freed is still reachable (the original's
        // nodes kept the pointer)
        crate::units::ffi::ee_units_resolve_referenced(id) as u64
    }
}

#[cfg(test)]
fn resolve(_id: u32) -> u64 {
    0
}

#[cfg(not(test))]
fn reference(unit: u64, add: bool) {
    crate::astar::modifier_obj::mod_host_unit_reference(unit, add)
}

#[cfg(test)]
fn reference(_unit: u64, _add: bool) {}

/// Resolve each endpoint after the map borrow ends. A missing lookup grid
/// makes the continent manager search the world's sector lists instead.
fn graph_ends(io: &mut EePathIo, lookup: impl Fn(i64, i64) -> u64) -> Query {
    read_world(|w| {
        for tile in io.i[..4].as_chunks_mut::<2>().0 {
            let xy = (tile[0] as i32, tile[1] as i32);
            let (x, y) = w.map().map_or(xy, |m| crate::astar::pm_apply::clamp(m, xy));
            tile.copy_from_slice(&[i64::from(x), i64::from(y)]);
        }
    });
    Query::GraphEnds([lookup(io.i[0], io.i[1]), lookup(io.i[2], io.i[3])])
}

/// Answer one remaining machine operation, forwarding only alternate-map lookups.
pub fn answer(op: i32, io: &mut EePathIo, services: &PathServices) -> Option<i64> {
    let h = io.h[0];
    let r = match op {
        EE_PATH_UNIT_ID => unit_id(h),
        EE_PATH_UNIT_RESOLVE => resolve(io.i[0] as u32) as i64,
        EE_PATH_UNIT_REFERENCE | EE_PATH_UNIT_DEREFERENCE => {
            reference(h, op == EE_PATH_UNIT_REFERENCE);
            0
        }
        EE_PATH_REQUEST_REFERENCE
        | EE_PATH_REQUEST_DEREFERENCE
        | EE_PATH_REQUEST_NEW
        | EE_PATH_REQUEST_SAVE
        | EE_PATH_REQUEST_LOAD
        | EE_PATH_AWAIT
        | EE_PATH_QUEUE_RESOLVE => request_op(op, io),
        EE_PATH_REBUILD => {
            // `gContinentManager.Rebuild()` (cm_passes.rs) on the world's map
            let map = read_world(|w| w.map().map_or(0, |m| m.as_handle()));
            let region = crate::astar::modifier_obj::influence_region_size();
            // SAFETY: the registered global record; the rebuild reads the world as the C++ member did
            i64::from(crate::astar::cm_passes::rebuild(map, region))
        }
        EE_PATH_SUB_SECTORS => cm_table(EeAStarCmTable::PathSubSectors).len() as i64,
        EE_PATH_SUB_SECTOR => i64::from(sub_sector(io.i[0]) != 0),
        EE_PATH_VIEW_NEW => {
            let view = crate::astar::world_view::EeAStarWorldView { map: io.h[1], quiet: false, ..Default::default() };
            io.payload = crate::astar::pm::PathPayload::ViewCallbacks(Some(Box::new(
                crate::astar::world_view::world_view_callbacks(view),
            )));
            1
        }
        EE_PATH_VIEW_FREE => 0,
        EE_PATH_BLOCKED_TILES => {
            let tiles = blocked_tiles(h, (io.i[0], io.i[1]), io.i[2] != 0, services.clock().time)?;
            io.payload = tiles_payload(&tiles);
            0
        }
        EE_PATH_UNIT_TILES => {
            let sea = read_world(|w| {
                UnitView::from_world_handle(w, h)
                    .map(|u| u.class_in(w).is_some_and(|c| c.unit_class().fields.mDomains & MOVEMENT_SEA != 0))
            })?;
            if sea {
                io.payload = tiles_payload(&unit_tiles(h, 0.0));
            }
            0
        }
        EE_PATH_GRAPH_OBJECT => sub_sector(io.i[0]) as i64,
        EE_PATH_CAPTURE_ACTIVE => i64::from(crate::app::capture_record::active()),
        EE_PATH_CAPTURE_COMMIT => {
            if let crate::astar::pm::PathPayload::Bytes(bytes) = &io.payload {
                crate::app::capture_record::commit(io.i[0] as u32, bytes);
            }
            0
        }
        _ => {
            let query = match op {
                EE_PATH_MAP => Query::Map,
                EE_PATH_MAP_SIZE => Query::MapSize,
                EE_PATH_UNIT_LOCATION => Query::Location,
                EE_PATH_UNIT_TILE => Query::Tile,
                EE_PATH_UNIT_PLAYER => Query::Player,
                EE_PATH_UNIT_PATH_TYPE => Query::PathType,
                EE_PATH_SS_INFO => Query::SectorInfo,
                EE_PATH_SS_NEIGHBOR => Query::Neighbor,
                EE_PATH_SS_IS_NEIGHBOR => Query::IsNeighbor,
                EE_PATH_GRAPH_ENDS => {
                    let record = crate::astar::world_view::cm();
                    graph_ends(io, |x, y| sub_sector_at(record, x, y))
                }
                EE_PATH_GRAPH_REVS_WORLD => {
                    Query::GraphRevs(sub_sector_at(crate::astar::world_view::cm(), io.i[2], io.i[3]))
                }
                EE_PATH_PATH_REVS => Query::PathRevs(
                    crate::astar::world_view::cm()
                        .is_none_or(|r| continent_at(r, io.i[0], io.i[1]) == continent_at(r, io.i[2], io.i[3])),
                ),
                EE_PATH_GOAL_UNIT => {
                    let ((x, y), allowed) = read_world(|w| {
                        let u = UnitView::from_world_handle(w, h)?;
                        let computer = u.player_in(w).is_some_and(|p| p.has_computer_player());
                        let transport = u.class_in(w).is_some_and(|c| TRANSPORT_CATEGORIES.contains(&c.category()));
                        Some((u.tile_xy(), !computer || transport))
                    })?;
                    io.i[0] = crate::astar::world_view::cm()
                        .filter(|r| (x as u32) < r.width && (y as u32) < r.height)
                        .map_or(0, |r| i64::from(r.continent_id_at(x as i32, y as i32)));
                    io.i[1] = i64::from(allowed);
                    return Some(0);
                }
                EE_PATH_UNIT_WAYPOINTS => Query::Waypoints,
                crate::astar::pm_bounded::EE_PATH_UNIT_WAYPOINT_POINTS => Query::WaypointPoints,
                EE_PATH_UNIT_GOAL_TILE => Query::GoalTile,
                _ => return unit_path_op(op, io),
            };
            return read_world(|w| query.run(w, io));
        }
    };
    Some(r)
}

/// The unit's path operations (the paths lane's round 1: the waypoint list and its bodies are Rust,
/// ee_sim::units waypoints.rs).
#[cfg(not(test))]
fn unit_path_op(op: i32, io: &mut EePathIo) -> Option<i64> {
    use crate::astar::pm_bounded::{EE_PATH_UNIT_DROP_PATH, EE_PATH_UNIT_SNAP, EE_PATH_UNIT_TAKE_PATH};
    use crate::units::waypoints;
    let h = io.h[0];
    match op {
        EE_PATH_UNIT_DROP_PATH => {
            waypoints::drop_path(h);
            Some(0)
        }
        EE_PATH_UNIT_TAKE_PATH => {
            let points = match std::mem::take(&mut io.payload) {
                crate::astar::pm::PathPayload::Points(pts) => pts,
                _ => Vec::new(),
            };
            let mut path: Vec<[f32; 3]> = points.iter().map(|p| [p.x, p.y, p.z]).collect();
            waypoints::take_path(h, &mut path, io.i[1] != 0);
            Some(0)
        }
        EE_PATH_UNIT_SNAP => {
            waypoints::snap_and_take(h, io.i[0] != 0);
            Some(0)
        }
        EE_PATH_AUTO_WAYPOINT => {
            let (from, goal, on_tile) = read_world(|w| {
                let u = UnitView::from_world_handle(w, h)?;
                Some((u.tile_xy(), auto_waypoint(w, &u), u.tile_in(w).is_some()))
            })?;
            let Some(at) = goal.filter(|_| on_tile) else { return Some(0) };
            io.i[0] = from.0;
            io.i[1] = from.1;
            io.i[3] = i64::from(ee_base::math::um::floor(at[1]));
            io.i[2] = i64::from(ee_base::math::um::floor(at[0]));
            waypoints::drop_path(h);
            Some(1)
        }
        EE_PATH_PENDING_UNIT => {
            waypoints::drop_path(h);
            let ((x, y), graph) = read_world(|w| {
                let u = UnitView::from_world_handle(w, h)?;
                Some((u.tile_xy(), u.goal_handle() != 0 && auto_waypoint(w, &u).is_none()))
            })?;
            io.i[0] = x;
            io.i[1] = y;
            Some(i64::from(graph))
        }
        crate::astar::graph_search::EE_PATH_APPLY_GRAPH_PATH => {
            let ids = match std::mem::take(&mut io.payload) {
                crate::astar::pm::PathPayload::Ids(ids) => ids,
                _ => Vec::new(),
            };
            crate::astar::pm_apply::request_unit_paths(io.h[1], io.h[2], &ids, io.h[3]);
            Some(0)
        }
        EE_PATH_UNIT_COUNT_REQUEST => Some(crate::astar::pm_apply::count_request(h)),
        crate::astar::pm_bounded::EE_PATH_UNIT_PATH_DONE => {
            crate::astar::pm_apply::path_done(h);
            Some(0)
        }
        crate::astar::pm_capture::EE_PATH_UNIT_CAPTURE => Some(crate::astar::pm_apply::capture_facts(h, io)),
        crate::astar::graph_search::EE_PATH_GRAPH_TERRAIN_FLAGS => {
            let class = crate::units::rec::unit_class_handle(h);
            if class == 0 {
                return None;
            }
            io.payload =
                crate::astar::pm::PathPayload::TerrainFlags(crate::units::gather_spot::class_terrain_flags(class, h));
            Some(0)
        }
        _ => None,
    }
}

/// The requests' operations (request.rs: the requests are Rust records).
fn request_op(op: i32, io: &mut EePathIo) -> i64 {
    use crate::astar::request;
    let h = io.h[0];
    let tile = |k: usize| [io.i[k] as i32, io.i[k + 1] as i32];
    match op {
        EE_PATH_REQUEST_REFERENCE => request::reference(h),
        EE_PATH_REQUEST_DEREFERENCE => request::dereference(h),
        EE_PATH_REQUEST_NEW => {
            let f = match io.payload {
                crate::astar::pm::PathPayload::RequestFlags(f) => f,
                _ => request::EePathAsgFlags::default(),
            };
            return request::new(io.i[0] as i32, io.i[1] as i32, tile(2), tile(4), &f.flags) as i64;
        }
        EE_PATH_REQUEST_SAVE => {
            io.payload = crate::astar::pm::PathPayload::RequestRecord(Box::new(request::record(h)));
        }
        EE_PATH_REQUEST_LOAD => {
            let r = match &io.payload {
                crate::astar::pm::PathPayload::RequestRecord(r) => r.as_ref(),
                _ => return 0,
            };
            return request::from_record(r) as i64;
        }
        EE_PATH_AWAIT => return request::await_op(io),
        _ => request::queue_resolve(),
    }
    0
}

/// Resolve the goal header and location from the same borrowed simulation.
fn auto_waypoint(world: &crate::World, u: &UnitView<'_>) -> Option<[f32; 3]> {
    if u.goal_in(world)?.0 != crate::units::location::GOAL_LOCATION {
        return None;
    }
    let crate::world::goal::GoalKind::Location(g) = world.goals().kind_state(u.goal_handle())? else {
        return None;
    };
    g.auto_waypoint.then_some(g.location)
}

#[cfg(test)]
fn unit_path_op(_op: i32, _io: &mut EePathIo) -> Option<i64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_end_lookup_can_reenter_the_world_without_a_lookup_grid() {
        let mut io = EePathIo::default();
        io.i[..4].copy_from_slice(&[2, 3, 4, 5]);
        let query = graph_ends(&mut io, |x, y| read_world(|_| (10 * x + y) as u64));
        assert_eq!(query.run(&crate::World::new(), &mut io), Some(0));
        assert_eq!(&io.h[..2], &[23, 45]);
    }

    #[test]
    fn graph_queries_borrow_only_the_given_world() {
        let mut world = crate::World::new();
        let (_, sector) = world.areas_mut().alloc(EeAStarCmTable::PathSectors);
        let (_, sub) = world.areas_mut().alloc(EeAStarCmTable::PathSubSectors);
        world.areas_mut().sector_mut(sector).unwrap().center = crate::astar::hull::EeHullPoint { x: 14, y: 23 };
        let rec = &mut world.areas_mut().sub_mut(sub).unwrap().rec;
        rec.sector = sector;
        rec.id = 19;
        rec.lists.neighbors.push(99);
        let mut io = EePathIo::default();
        io.h[0] = sub;
        io.h[1] = 99;
        assert_eq!(Query::SectorInfo.run(&world, &mut io), Some(0));
        assert_eq!((io.i[0], io.i[2], io.i[3], io.i[4]), (19, 1, 14, 23));
        assert_eq!(Query::IsNeighbor.run(&world, &mut io), Some(1));
        io.i[0] = 0;
        assert_eq!(Query::Neighbor.run(&world, &mut io), Some(99));
        assert_eq!(Query::Neighbor.run(&crate::World::new(), &mut io), Some(0));
    }

    #[test]
    fn the_distance_is_the_truncated_root() {
        assert_eq!(tile_distance((0, 0), (3, 4)), 5);
        assert_eq!(tile_distance((10, 10), (11, 12)), 2);
        assert_eq!(tile_distance((5, 5), (5, 5)), 0);
        assert_eq!(tile_distance((0, 0), (-7, 0)), 7);
    }

    fn sea(handle: u64) -> Contact {
        Contact { handle, domains: MOVEMENT_SEA, category: 1, sphere: 1.0, ..Default::default() }
    }

    #[test]
    fn a_blocker_is_a_stopped_sea_unit_of_the_walkers_kind_outside_its_group() {
        let c = sea(2);
        assert!(blocks(&c, 1, 0, false));
        assert!(!blocks(&c, 2, 0, false), "the walker itself");
        assert!(!blocks(&Contact { velocity: 0.5, ..c }, 1, 0, false), "moving");
        assert!(!blocks(&Contact { domains: 1, ..c }, 1, 0, false), "not at sea");
        assert!(!blocks(&c, 1, 0, true), "a submerged walker");
        assert!(blocks(&Contact { category: CATEGORY_SEA_ANIMAL, ..c }, 1, 0, true));
        let grouped = Contact { active_group: 9, ..c };
        assert!(!blocks(&grouped, 1, 9, false), "the walker's group");
        assert!(blocks(&grouped, 1, 8, false));
        let dock = Contact { category: CATEGORY_NAVAL_BUILDING, air_traffic_type: 1, ..grouped };
        assert!(blocks(&dock, 1, 9, false), "a carrier dock always");
    }

    #[test]
    fn small_blockers_count_only_while_push_immune() {
        let c = sea(2);
        assert!(big_enough(&c, 1.0, 100));
        assert!(!big_enough(&c, 2.0, 100));
        assert!(big_enough(&Contact { push_immune_until: 101, ..c }, 2.0, 100));
        assert!(!big_enough(&Contact { push_immune_until: 100, ..c }, 2.0, 100));
    }

    #[test]
    fn the_new_blocked_tiles_are_last_first_without_the_goal_or_known_ones() {
        let mut out = vec![(9, 9)];
        new_blocked(&[(1, 1), (2, 2), (3, 3), (4, 4)], (3, 3), &[(1, 1)], &mut out);
        assert_eq!(out, vec![(9, 9), (4, 4), (2, 2)]);
    }
}
