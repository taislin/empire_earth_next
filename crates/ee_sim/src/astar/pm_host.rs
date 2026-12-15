//! The path manager's host operations that read the world (`EEPathManagerHost` and `EEPathBoundedHost` of
//! EEPathManager.cpp, AI Thread cluster round 6): the units' ids, tiles, players and classes through the world
//! views (`crate::world`), the continent manager's sub sectors from its record, the searches' views, the blocked
//! tiles of a sea walker and the capture records. Game-owned terrain
//! lookups use the typed callbacks installed with the path manager.

use crate::astar::cm::{EeAStarCmRecord, EeAStarCmTable};
use crate::astar::continent_grid::EePoint;
use crate::astar::graph::Obj;
use crate::astar::graph_search::{GraphEnd, GraphWorld, SubSector};
use crate::astar::path_search::TileWorld;
use crate::astar::path_splice::{path_revs, EePathPoint};
use crate::astar::pm::*;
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
    let tiles = crate::units::uu_ffi::unit_tiles(unit, margin);
    tiles.iter().map(|t| (i64::from(t[0]), i64::from(t[1]))).collect()
}

#[cfg(test)]
fn unit_tiles(_unit: u64, _margin: f32) -> Vec<(i64, i64)> {
    Vec::new()
}

fn points(tiles: Vec<(i64, i64)>) -> Vec<EePoint> {
    tiles.into_iter().map(|(x, y)| EePoint { x: x as i32, y: y as i32 }).collect()
}

impl TileWorld for PathServices {
    fn map(&self) -> u64 {
        read_world(|w| w.map().map_or(0, |m| m.as_handle()))
    }
    fn map_size(&self, map: u64) -> i32 {
        if map == 0 {
            return 0;
        }
        read_world(|w| w.map().map_or(0, |m| m.size() as i32))
    }
    fn new_view(&mut self, map: u64) -> crate::astar::ffi::EeAStarViewCallbacks {
        let view = crate::astar::world_view::EeAStarWorldView {
            map,
            quiet: false,
            notes: crate::astar::search_note::Notes::new(self.recording.clone()),
            ..Default::default()
        };
        crate::astar::world_view::world_view_callbacks(view)
    }
    fn reference(&mut self, unit: u64, add: bool) {
        reference(unit, add)
    }
    fn goal_unit(&self, unit: u64) -> (u16, bool) {
        let Some(((x, y), allowed)) = read_world(|w| {
            let u = UnitView::from_world_handle(w, unit)?;
            let computer = u.player_in(w).is_some_and(|p| p.has_computer_player());
            let transport = u.class_in(w).is_some_and(|c| TRANSPORT_CATEGORIES.contains(&c.category()));
            Some((u.tile_xy(), !computer || transport))
        }) else {
            return (0, false);
        };
        let continent = crate::astar::world_view::cm()
            .filter(|r| (x as u32) < r.width && (y as u32) < r.height)
            .map_or(0, |r| r.continent_id_at(x as i32, y as i32));
        (continent, allowed)
    }
    fn unit_tiles(&self, unit: u64) -> Vec<EePoint> {
        let sea = read_world(|w| {
            UnitView::from_world_handle(w, unit)
                .and_then(|u| u.class_in(w))
                .is_some_and(|c| c.unit_class().fields.mDomains & MOVEMENT_SEA != 0)
        });
        if sea {
            points(unit_tiles(unit, 0.0))
        } else {
            Vec::new()
        }
    }
    fn blocked_tiles(&self, unit: u64, goal: EePoint, wide: bool) -> Vec<EePoint> {
        points(blocked_tiles(unit, (goal.x.into(), goal.y.into()), wide, self.clock().time).unwrap_or_default())
    }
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

/// The unit id of a handle (`EEUnitHandleID`): reported once when the unit has none.
fn unit_id(h: u64) -> u32 {
    let id = crate::astar::world_view::read_unit(h, |u| u.rts.mUnitID).unwrap_or(u32::MAX);
    if id == u32::MAX {
        let reported = crate::astar::world_view::write_world(|world| {
            std::mem::replace(&mut world.reported_missing_path_unit, true)
        });
        if !reported {
            eprintln!("EE-HANDLE: a handle to a unit without an id ({h:#x}): it resolves to nothing");
        }
    }
    id
}

fn resolve(world: &crate::World, id: u32) -> u64 {
    // a node holds a reference: a unit it invalidated but has not freed is still reachable (the original's
    // nodes kept the pointer)
    crate::units::ffi::UnitLookup::Held.resolve_in(world, id) as u64
}

#[cfg(not(test))]
fn reference(unit: u64, add: bool) {
    crate::astar::modifier_obj::mod_host_unit_reference(unit, add)
}

#[cfg(test)]
fn reference(_unit: u64, _add: bool) {}

fn sector(world: &crate::World, obj: Obj) -> SubSector {
    let areas = world.areas();
    let Some(s) = areas.sub(obj as u64) else { return SubSector::default() };
    let c = areas.sector(s.sector).map(|r| r.center).unwrap_or_default();
    SubSector {
        id: s.id as i32,
        kind: s.kind as i64,
        neighbors: s.lists.neighbors.len() as u32,
        center: (c.x, c.y),
        links: s.lists.links.len(),
        sector: s.sector,
    }
}

fn neighbors(world: &crate::World, obj: Obj) -> &[u64] {
    world.areas().sub(obj as u64).map_or(&[], |s| &s.lists.neighbors)
}

/// Release the map before the two sub-sector lookups. With no lookup
/// grid the continent manager searches the world's sector lists instead.
fn graph_ends(tiles: [(i32, i32); 2], lookup: impl Fn(i64, i64) -> u64) -> [GraphEnd; 2] {
    let tiles = read_world(|w| tiles.map(|xy| w.map().map_or(xy, |m| crate::astar::pm_apply::clamp(m, xy))));
    let handles = tiles.map(|(x, y)| lookup(x.into(), y.into()) as Obj);
    read_world(|world| {
        std::array::from_fn(|i| {
            let handle = handles[i];
            let sub = sector(world, handle);
            GraphEnd { tile: tiles[i], handle, id: sub.id, center: EePoint { x: sub.center.0, y: sub.center.1 } }
        })
    })
}

impl GraphWorld for PathServices {
    fn sector_count(&self) -> usize {
        cm_table(EeAStarCmTable::PathSubSectors).len()
    }
    fn object(&self, id: i32) -> Obj {
        sub_sector(id.into()) as Obj
    }
    fn sector(&self, obj: Obj) -> SubSector {
        read_world(|w| sector(w, obj))
    }
    fn neighbor(&self, obj: Obj, index: u32) -> Obj {
        read_world(|w| neighbors(w, obj).get(index as usize).copied().unwrap_or(0) as Obj)
    }
    fn is_neighbor(&self, obj: Obj, other: Obj) -> bool {
        read_world(|w| neighbors(w, obj).contains(&(other as u64)))
    }
    fn reference(&mut self, unit: u64, add: bool) {
        reference(unit, add)
    }
    fn unit_id(&self, unit: u64) -> u32 {
        unit_id(unit)
    }
    fn terrain_flags(&self, unit: u64) -> Option<[bool; 17]> {
        #[cfg(not(test))]
        {
            let class = crate::units::rec::unit_class_handle(unit);
            (class != 0).then(|| crate::units::gather_spot::class_terrain_flags(class, unit))
        }
        #[cfg(test)]
        {
            let _ = unit;
            None
        }
    }
    fn endpoints(&self, tiles: [(i32, i32); 2]) -> [GraphEnd; 2] {
        let record = crate::astar::world_view::cm();
        graph_ends(tiles, |x, y| sub_sector_at(record, x, y))
    }
    fn graph_cost(&self, unit: u64, [from, to]: [(i32, i32); 2]) -> (i64, usize, u32) {
        let s = sub_sector_at(crate::astar::world_view::cm(), to.0.into(), to.1.into());
        let distance = tile_distance((from.0.into(), from.1.into()), (to.0.into(), to.1.into()));
        read_world(|w| {
            let kind = w.areas().sub(s).map_or(0, |sr| sr.kind as usize);
            let citizen = UnitView::from_world_handle(w, unit)
                .filter(|u| u.player_in(w).is_some_and(|p| p.has_computer_player()) && u.complex_fields().mIsCitizen)
                .map_or(u32::MAX, |u| u.id());
            (distance, kind, citizen)
        })
    }
    fn apply_path(&mut self, unit: u64, request: u64, ids: &[i32], start: Obj) {
        #[cfg(not(test))]
        crate::astar::pm_apply::request_unit_paths(unit, request, ids, start as u64);
        #[cfg(test)]
        let _ = (unit, request, ids, start);
    }
}

type Tile = (i32, i32);
/// The manager's world reads and unit updates. Unit path callbacks may
/// synchronously re-enter the manager and must run outside world borrows.
pub trait PathUnits {
    fn path_unit_id(&mut self, unit: u64) -> u32;
    fn resolve_unit(&mut self, id: u32) -> u64;
    fn unit_reference(&mut self, unit: u64, add: bool);
    fn rebuild_regions(&mut self, owner: &dyn crate::world::game_hooks::GameWorld) -> bool;
    fn sub_sectors(&mut self) -> i64;
    fn has_sector(&mut self, id: i32) -> bool;
    fn current_map(&mut self) -> u64;
    fn map_extent(&mut self, map: u64) -> i32;
    fn recording(&mut self) -> bool;
    fn commit_record(&mut self, tag: u32, bytes: &[u8]);
    fn unit_location(&mut self, unit: u64) -> (f32, f32);
    fn unit_tile(&mut self, unit: u64) -> Tile;
    fn unit_player(&mut self, unit: u64) -> i64;
    fn path_type(&mut self, unit: u64) -> i64;
    fn path_budget(&mut self, unit: u64, from: Tile, to: Tile) -> i32;
    fn waypoint_count(&mut self, unit: u64) -> usize;
    fn waypoints(&mut self, unit: u64) -> Vec<EePathPoint>;
    fn goal_tile(&mut self, unit: u64) -> Option<Tile>;
    fn drop_path(&mut self, unit: u64);
    fn take_path(&mut self, unit: u64, points: &[EePathPoint], flag: bool);
    fn snap_path(&mut self, unit: u64, taken: bool);
    fn auto_path(&mut self, unit: u64) -> Option<(Tile, Tile)>;
    fn pending_path(&mut self, unit: u64) -> (Tile, bool);
    fn count_request(&mut self, unit: u64) -> bool;
    fn path_done(&mut self, unit: u64);
}
impl PathUnits for PathServices {
    fn path_unit_id(&mut self, unit: u64) -> u32 {
        unit_id(unit)
    }
    fn resolve_unit(&mut self, id: u32) -> u64 {
        if id == u32::MAX {
            0
        } else {
            read_world(|w| resolve(w, id))
        }
    }
    fn unit_reference(&mut self, unit: u64, add: bool) {
        reference(unit, add)
    }
    fn rebuild_regions(&mut self, owner: &dyn crate::world::game_hooks::GameWorld) -> bool {
        let map = super::cm_passes::RegionOwner(owner).inspect(|w| w.map().map_or(0, |m| m.as_handle()));
        crate::astar::cm_passes::rebuild(owner, map)
    }
    fn sub_sectors(&mut self) -> i64 {
        self.sector_count() as i64
    }
    fn has_sector(&mut self, id: i32) -> bool {
        self.object(id) != 0
    }
    fn current_map(&mut self) -> u64 {
        self.map()
    }
    fn map_extent(&mut self, map: u64) -> i32 {
        self.map_size(map)
    }
    fn recording(&mut self) -> bool {
        self.recording.active()
    }
    fn commit_record(&mut self, tag: u32, bytes: &[u8]) {
        self.recording.commit(tag, bytes);
    }
    fn unit_location(&mut self, unit: u64) -> (f32, f32) {
        read_world(|w| {
            UnitView::from_world_handle(w, unit)
                .map(|u| {
                    let p = u.location_in(w);
                    (p[0], p[1])
                })
                .unwrap_or_default()
        })
    }
    fn unit_tile(&mut self, unit: u64) -> Tile {
        read_world(|w| {
            UnitView::from_world_handle(w, unit)
                .map(|u| {
                    let (x, y) = u.tile_xy();
                    (x as i32, y as i32)
                })
                .unwrap_or_default()
        })
    }
    fn unit_player(&mut self, unit: u64) -> i64 {
        read_world(|w| UnitView::from_world_handle(w, unit).and_then(|u| u.player_in(w)).map_or(0, |p| p.id().into()))
    }
    fn path_type(&mut self, unit: u64) -> i64 {
        read_world(|w| {
            let Some(u) = UnitView::from_world_handle(w, unit) else {
                return 0;
            };
            if can_move_on_terrain(w, &u, 1) {
                2
            } else if can_move_on_terrain(w, &u, 0xc) {
                0x10
            } else {
                1
            }
        })
    }
    fn path_budget(&mut self, unit: u64, from: Tile, to: Tile) -> i32 {
        let from = (i64::from(from.0), i64::from(from.1));
        let to = (i64::from(to.0), i64::from(to.1));
        let same = crate::astar::world_view::cm()
            .is_none_or(|r| continent_at(r, from.0, from.1) == continent_at(r, to.0, to.1));
        read_world(|w| {
            let Some(u) = UnitView::from_world_handle(w, unit) else {
                // With no unit, the original request's coordinates were left unchanged.
                return path_revs(from.0 as i32, from.1 != 0, to.0 != 0);
            };
            let amphibious = can_move_on_terrain(w, &u, 0) && can_move_on_terrain(w, &u, 1);
            path_revs(tile_distance(from, to) as i32, amphibious, same)
        })
    }
    fn waypoint_count(&mut self, unit: u64) -> usize {
        read_world(|w| w.units().get_by_handle(unit).and_then(|u| u.waypoints.as_deref()).map_or(0, |l| l.len()))
    }
    fn waypoints(&mut self, unit: u64) -> Vec<EePathPoint> {
        read_world(|w| {
            w.units()
                .get_by_handle(unit)
                .and_then(|u| u.waypoints.as_deref())
                .map(|l| l.locations().iter().map(|p| EePathPoint { x: p[0], y: p[1], z: p[2] }).collect())
                .unwrap_or_default()
        })
    }
    fn goal_tile(&mut self, unit: u64) -> Option<Tile> {
        read_world(|w| auto_waypoint(w, &UnitView::from_world_handle(w, unit)?).map(|at| (at[0] as i32, at[1] as i32)))
    }
    fn drop_path(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::units::waypoints::drop_path(unit);
        }
        #[cfg(test)]
        {
            let _ = unit;
        }
    }
    fn take_path(&mut self, unit: u64, points: &[EePathPoint], flag: bool) {
        #[cfg(not(test))]
        {
            let mut path: Vec<_> = points.iter().map(|p| [p.x, p.y, p.z]).collect();
            crate::units::waypoints::take_path(unit, &mut path, flag);
        }
        #[cfg(test)]
        {
            let _ = (unit, points, flag);
        }
    }
    fn snap_path(&mut self, unit: u64, taken: bool) {
        #[cfg(not(test))]
        {
            crate::units::waypoints::snap_and_take(unit, taken);
        }
        #[cfg(test)]
        {
            let _ = (unit, taken);
        }
    }
    fn auto_path(&mut self, unit: u64) -> Option<(Tile, Tile)> {
        let ((x, y), goal, on_tile) = read_world(|w| {
            let u = UnitView::from_world_handle(w, unit)?;
            Some((u.tile_xy(), auto_waypoint(w, &u), u.tile_in(w).is_some()))
        })?;
        let at = goal.filter(|_| on_tile)?;
        let to = (ee_base::math::um::floor(at[0]), ee_base::math::um::floor(at[1]));
        self.drop_path(unit);
        Some(((x as i32, y as i32), to))
    }
    fn pending_path(&mut self, unit: u64) -> (Tile, bool) {
        self.drop_path(unit);
        read_world(|w| {
            let Some(u) = UnitView::from_world_handle(w, unit) else { return Default::default() };
            let (x, y) = u.tile_xy();
            ((x as i32, y as i32), u.goal_handle() != 0 && auto_waypoint(w, &u).is_none())
        })
    }
    fn count_request(&mut self, unit: u64) -> bool {
        #[cfg(not(test))]
        {
            crate::astar::pm_apply::count_request(unit)
        }
        #[cfg(test)]
        {
            let _ = unit;
            false
        }
    }
    fn path_done(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::astar::pm_apply::path_done(unit);
        }
        #[cfg(test)]
        {
            let _ = unit;
        }
    }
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
mod tests {
    use super::*;

    #[test]
    fn absent_unit_preserves_the_original_coordinate_budget_inputs() {
        let mut services = PathServices { recording: Default::default(), closest_tile: |_, _| unreachable!() };
        assert_eq!(services.path_budget(0, (20, 0), (0, 13)), 20 * 40);
        assert_eq!(services.path_budget(0, (20, 1), (0, 13)), 20 * 140);
        assert_eq!(services.path_budget(0, (20, 0), (1, 13)), 20 * 140);
    }

    #[test]
    fn graph_end_lookup_can_reenter_the_world_without_a_lookup_grid() {
        let ends = graph_ends([(2, 3), (4, 5)], |x, y| read_world(|_| (10 * x + y) as u64));
        assert_eq!(ends.map(|e| e.handle), [23, 45]);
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
        let facts = super::sector(&world, sub as Obj);
        assert_eq!((facts.id, facts.neighbors, facts.center), (19, 1, (14, 23)));
        assert!(neighbors(&world, sub as Obj).contains(&99));
        assert_eq!(neighbors(&world, sub as Obj)[0], 99);
        assert!(neighbors(&crate::World::new(), sub as Obj).is_empty());
    }

    #[test]
    fn path_unit_resolution_keeps_held_entries_only_in_their_own_world() {
        let mut a = crate::World::new();
        let mut b = crate::World::new();
        a.unit_ids.register(7, 0x1100);
        b.unit_ids.register(7, 0x2200);
        assert_eq!(resolve(&a, u32::MAX), 0);
        assert_eq!(resolve(&a, 7), 0x1100);
        assert_eq!(resolve(&b, 7), 0x2200);
        assert!(a.unit_ids.unregister(7, 0x1100));
        assert_eq!(resolve(&a, 7), 0x1100);
        assert_eq!(resolve(&b, 7), 0x2200);
        assert!(!a.unit_ids.unregister(7, 0x1100));
        assert_eq!(resolve(&a, 7), 0);
        assert_eq!(resolve(&b, 7), 0x2200);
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
