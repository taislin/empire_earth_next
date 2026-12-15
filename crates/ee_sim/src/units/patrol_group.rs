//! The patrol group's bodies (`EEPPatrolGroup`, Physics Thread/EEPPatrolGroup.cpp 0x16066d..0x16100f; the physics
//! models' lane, round 2): the patrol points a group of units walks. The C++ class stays the type its holders use
//! (a reference-counted object whose members, the point list, the id and the two flags, they read); every member
//! function's body is here, over [`PatrolGroupHost`]: the group's fields, the points' units, the map's tiles, the
//! path point's creation and death, the player's selection and the saved game's typed calls.
//!
//! The id counter (`0x531d8c`) is Rust's: `PatrolGroups::take_id`, `PatrolGroups::reset_ids`, the saved game's raise.
//!
//! Points are handles (the units' addresses). Between `Load` and `RepairPointers` a point is the saved id in the
//! pointer's place, as the original kept it (`USavedID` reads it back as its low 32 bits).

use super::player::PlayerMutation;
use crate::arena::Arena;
use crate::ids::PatrolGroupId;

/// The patrol group's fields that the bodies read and write (`mID`, `mIsLoop`, `mIsTownPatrol`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupFields {
    pub id: u32,
    pub is_loop: bool,
    pub is_town_patrol: bool,
}

/// Immutable save data, gathered before any file operation.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PatrolSave {
    pub fields: GroupFields,
    pub ids: Vec<u32>,
    pub next_id: u32,
}

/// The C++ the bodies call (the FFI adapter; the tests' mock).
pub trait PatrolGroupHost {
    /// the group's `mPatrolPoints` and its replacement
    fn points(&mut self, group: u64) -> Vec<u64>;
    fn set_points(&mut self, group: u64, points: &[u64]);
    fn insert_created(&mut self, group: u64, (unit, after): (u64, u64)) {
        let mut points = self.points(group);
        let at = if after != 0 { (index_in(&points, after, self) + 1).min(points.len()) } else { points.len() };
        points.insert(at, unit);
        self.set_points(group, &points);
    }
    fn take_points(&mut self, group: u64) -> Vec<u64> {
        let points = self.points(group);
        self.set_points(group, &[]);
        points
    }
    fn remove_point(&mut self, group: u64, unit: u64) -> bool {
        let mut points = self.points(group);
        let empty = remove_first(&mut points, unit);
        self.set_points(group, &points);
        empty
    }
    fn close_route(&mut self, group: u64, points: &[u64]) {
        self.set_points(group, points);
        self.make_loop(group);
    }
    /// the group's `mID`, `mIsLoop`, `mIsTownPatrol` and their store
    fn fields(&mut self, group: u64) -> GroupFields;
    fn make_loop(&mut self, group: u64);
    /// Store the fields read so far. The counter floor is zero until a saved counter was read successfully.
    fn load_fields(&mut self, group: u64, fields: GroupFields, next_id_floor: u32);
    /// a point unit's `GetTileX()`, `GetTileY()` (its `GetTile()`)
    fn unit_tile(&mut self, unit: u64) -> (i64, i64);
    /// a unit's `DistanceSquaredToTileXY(x, y)`
    fn distance_squared_to_tile(&mut self, unit: u64, x: i64, y: i64) -> f32;
    /// the map's tile at `((long)x, (long)y)`: its `GetHeight()` and whether it `HasUnit(probe)` (probe 0: not asked)
    fn tile_at(&mut self, x: f32, y: f32, probe: u64) -> (f32, bool);
    /// a new path point unit (`gUnitClassTable[kUnitTypePathPoint]->CreateUnit((long)x, (long)y, player, 0, NULL)`)
    /// with `SetPatrolGroup(group)`
    fn create_point(&mut self, group: u64, x: f32, y: f32, player: u32) -> u64;
    /// a unit's `SetPatrolGroup(group)` (0: NULL) and its `GetPatrolGroup()`
    fn set_patrol_group(&mut self, unit: u64, group: u64);
    fn patrol_group_of(&mut self, unit: u64) -> u64;
    /// the unit's `Kill(1, 0, 0)` (when `kill`), then its player's `KillUnit(unit, false)`
    fn kill_unit(&mut self, unit: u64, kill: bool);
    /// the unit's player's `RemovePatrolGroup(group)` (may free the group: nothing reads it after)
    fn remove_from_player(&mut self, unit: u64, group: u64);
    /// the player's `TrySelectUnit(unit, flag)`
    fn try_select(&mut self, player: u64, unit: u64, flag: bool) -> bool;
    /// The world's complex unit of an ID (0 for none).
    fn find_unit(&mut self, id: u32) -> u64;
    /// `EESaveHasLiveState(major, minor)`
    fn live_state(&mut self, major: u32, minor: u32) -> bool;
    /// the file's typed calls (`unsigned long`, `bool`): the result code; a read gives back what the file left in
    /// the value it was handed
    fn write_u32(&mut self, value: u32) -> i32;
    fn write_bool(&mut self, value: bool) -> i32;
    fn read_u32(&mut self, value: &mut u32) -> i32;
    fn read_bool(&mut self, value: &mut bool) -> i32;
}

/// `kErrorOK`
const OK: i32 = 0;

/// `~EEPPatrolGroup` (0x1606cc): every point is detached and killed, the list emptied.
pub fn destroy(group: u64, host: &mut dyn PatrolGroupHost) {
    detach_points(host.points(group), host);
    host.set_points(group, &[]);
}

fn detach_points(points: Vec<u64>, host: &mut dyn PatrolGroupHost) {
    for unit in points {
        host.set_patrol_group(unit, 0);
        host.kill_unit(unit, false);
    }
}

/// `AddPoint` (0x160727): a point at the end at the tile's height; a point on the first point's tile closes the loop
/// instead.
pub fn add_point(group: u64, x: f32, y: f32, player: u32, host: &mut dyn PatrolGroupHost) {
    let points = host.points(group);
    let probe = points.first().copied().unwrap_or(0);
    let (height, has) = host.tile_at(x, y, probe);
    if !points.is_empty() && has {
        host.make_loop(group);
    } else {
        append_point(group, [x, y, height], player, host);
    }
}

/// `AppendPatrolPoint` (0x1607c8): after the last point.
pub fn append_point(group: u64, point: [f32; 3], player: u32, host: &mut dyn PatrolGroupHost) {
    let last = host.points(group).last().copied().unwrap_or(0);
    insert_point(group, point, player, last, host);
}

/// `GetNearest` (0x1607f4): the point nearest to the tile, the first of equals; 0 when there is none.
pub fn nearest(group: u64, x: i64, y: i64, host: &mut dyn PatrolGroupHost) -> u64 {
    let points = host.points(group);
    nearest_of(&points, x, y, host)
}

fn nearest_of<H: PatrolGroupHost + ?Sized>(points: &[u64], x: i64, y: i64, host: &mut H) -> u64 {
    nearest_by(points, |unit| host.distance_squared_to_tile(unit, x, y))
}

fn nearest_by(points: &[u64], mut distance_to: impl FnMut(u64) -> f32) -> u64 {
    let Some(&first) = points.first() else {
        return 0;
    };
    let mut result = first;
    for &unit in &points[1..] {
        let distance = distance_to(unit);
        if distance_to(result) > distance {
            result = unit;
        }
    }
    result
}

/// `IndexOf` (0x1608db): the point's index, else the index of the point nearest to the unit's tile (the list's size
/// when there is none).
pub fn index_of(group: u64, unit: u64, host: &mut dyn PatrolGroupHost) -> usize {
    let points = host.points(group);
    index_in(&points, unit, host)
}

fn index_in<H: PatrolGroupHost + ?Sized>(points: &[u64], unit: u64, host: &mut H) -> usize {
    point_index(points, unit, || {
        let (x, y) = host.unit_tile(unit);
        nearest_of(points, x, y, host)
    })
}

fn point_index(points: &[u64], unit: u64, nearest: impl FnOnce() -> u64) -> usize {
    if let Some(i) = points.iter().position(|&point| point == unit) {
        return i;
    }
    let near = nearest();
    points.iter().position(|&point| near != 0 && point == near).unwrap_or(points.len())
}

enum Direction {
    Next,
    Previous,
}

fn adjacent(points: &[u64], index: Option<usize>, direction: Direction, looped: impl FnOnce() -> bool) -> u64 {
    let Some(&first) = points.first() else { return 0 };
    let Some(index) = index else { return first };
    match direction {
        Direction::Next => {
            if index + 1 < points.len() {
                points[index + 1]
            } else if looped() || points.len() == 1 {
                first
            } else {
                0
            }
        }
        Direction::Previous => {
            if index > 0 {
                points[index - 1]
            } else if looped() {
                points[points.len() - 1]
            } else {
                0
            }
        }
    }
}

/// `GetNext` (0x16085d): the point after the unit's (the first for none); the first again in a loop or a one-point
/// patrol, else 0 past the end.
pub fn next(group: u64, unit: u64, host: &mut dyn PatrolGroupHost) -> u64 {
    let points = host.points(group);
    let index = (!points.is_empty() && unit != 0).then(|| index_in(&points, unit, host));
    adjacent(&points, index, Direction::Next, || host.fields(group).is_loop)
}

/// `GetPrevious` (0x16098a): the point before the unit's (the first for none); the last in a loop, else 0 at the
/// start.
pub fn previous(group: u64, unit: u64, host: &mut dyn PatrolGroupHost) -> u64 {
    let points = host.points(group);
    let index = (!points.is_empty() && unit != 0).then(|| index_in(&points, unit, host));
    adjacent(&points, index, Direction::Previous, || host.fields(group).is_loop)
}

/// `GetLast` (0x16363e): the last point, 0 when there is none.
pub fn last(group: u64, host: &mut dyn PatrolGroupHost) -> u64 {
    host.points(group).last().copied().unwrap_or(0)
}

/// `InsertPatrolPointAt` (0x1609e4): a point at the map position, at its tile's height, after the unit's.
pub fn insert_point_at(group: u64, x: f32, y: f32, player: u32, after: u64, host: &mut dyn PatrolGroupHost) {
    let (height, _) = host.tile_at(x, y, 0);
    insert_point(group, [x, y, height], player, after, host);
}

/// `InsertPatrolPoint` (0x160a58): a new path point unit at the spot, after the given point (at the end for none).
pub fn insert_point(group: u64, point: [f32; 3], player: u32, after: u64, host: &mut dyn PatrolGroupHost) {
    let unit = host.create_point(group, point[0], point[1], player);
    host.insert_created(group, (unit, after));
}

/// `RemoveUnit` (0x160b72): drops the point; the player releases the group once it has none.
pub fn remove_unit(group: u64, unit: u64, host: &mut dyn PatrolGroupHost) {
    if host.remove_point(group, unit) {
        host.remove_from_player(unit, group);
    }
}

/// `Select` (0x160d70): the points selected for the player, up to the first that cannot be.
pub fn select(group: u64, player: u64, flag: bool, host: &mut dyn PatrolGroupHost) {
    let points = host.points(group);
    for unit in points {
        if !host.try_select(player, unit, flag) {
            break;
        }
    }
}

/// `SetPatrolPoints` (0x160da9): the route replaced by the tiles: points on no listed tile are killed, missing ones
/// added, the points ordered as listed, as a closed loop.
pub fn set_points(group: u64, tiles: &[(i64, i64)], player: u32, host: &mut dyn PatrolGroupHost) {
    let mut points = host.points(group);
    let mut i = 0;
    while i < points.len() {
        let unit = points[i];
        let tile = host.unit_tile(unit);
        if !tiles.contains(&tile) {
            host.set_patrol_group(unit, 0);
            host.kill_unit(unit, true);
            points.remove(i);
            host.set_points(group, &points);
        } else {
            i += 1;
        }
    }
    for &(x, y) in tiles {
        let points = host.points(group);
        if find_on_tile(&points, (x, y), host).is_none() {
            add_point(group, x as f32, y as f32, player, host);
        }
    }
    let points = host.points(group);
    let mut kept = Vec::with_capacity(tiles.len());
    for &tile in tiles {
        // the original dereferences find_if's result unchecked; every listed tile has its point by now
        if let Some(unit) = find_on_tile(&points, tile, host) {
            kept.push(unit);
        }
    }
    host.close_route(group, &kept);
}

fn find_on_tile(points: &[u64], tile: (i64, i64), host: &mut dyn PatrolGroupHost) -> Option<u64> {
    points.iter().copied().find(|&unit| host.unit_tile(unit) == tile)
}

/// File reads can fail after any word. A missing count retains the old
/// points and a missing counter must not advance the saved ID floor.
struct RestoredRoute {
    fields: GroupFields,
    points: Option<Vec<u64>>,
    floor: u32,
    id_read: bool,
    result: i32,
}

impl RestoredRoute {
    fn read(mut fields: GroupFields, major: u32, minor: u32, host: &mut dyn PatrolGroupHost) -> Self {
        let mut points = None;
        let mut floor = 0;
        let mut count = 0u32;
        let mut result = host.read_u32(&mut fields.id);
        let id_read = result == OK;
        if result == OK {
            result = host.read_u32(&mut count);
        }
        if result == OK {
            let mut ids = Vec::new();
            for _ in 0..count {
                let mut id = u32::MAX;
                result = host.read_u32(&mut id);
                if result != OK {
                    break;
                }
                ids.push(u64::from(id));
            }
            points = Some(ids);
            if result == OK {
                result = host.read_bool(&mut fields.is_loop);
            }
            if result == OK && host.live_state(major, minor) {
                result = host.read_bool(&mut fields.is_town_patrol);
                if result == OK {
                    let mut next = 0;
                    result = host.read_u32(&mut next);
                    if result == OK {
                        floor = next;
                    }
                }
            }
        }
        Self { fields, points, floor, id_read, result }
    }

    /// A newly loaded route consumes a provisional number even on a failed
    /// read. The archive still holds the only reference until it publishes
    /// the route or releases the partially restored points.
    fn install(self, groups: &mut PatrolGroups) -> (u64, i32) {
        let provisional = groups.take_id();
        let mut fields = self.fields;
        if !self.id_read {
            fields.id = provisional;
        }
        groups.next_id = groups.next_id.max(self.floor);
        let route = EeUnitsPatrolGroup { refs: 1, points: self.points.unwrap_or_default(), fields };
        (groups.alloc(route).to_raw(), self.result)
    }
}

#[cfg(not(test))]
impl super::player_native::PlayerMutation for RestoredRoute {
    type Output = (u64, i32);
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        self.install(world.patrol_groups_mut())
    }
}

/// `Load` (0x160ade) into an existing group. The first failed read stops the stream.
pub fn load(group: u64, major: u32, minor: u32, host: &mut dyn PatrolGroupHost) -> i32 {
    let restored = RestoredRoute::read(host.fields(group), major, minor, host);
    if let Some(points) = restored.points {
        host.set_points(group, &points);
    }
    host.load_fields(group, restored.fields, restored.floor);
    restored.result
}

/// `RepairPointers` (0x160bf2): the loaded ids back to point units, claiming those of no group or another; 3 at the
/// first id with no unit.
pub fn repair_pointers(group: u64, host: &mut dyn PatrolGroupHost) -> i32 {
    let ids = host.take_points(group);
    let mut points = Vec::new();
    let mut result = 0;
    for id in ids {
        if result != 0 {
            break;
        }
        let unit = host.find_unit(id as u32);
        if unit != 0 {
            if host.patrol_group_of(unit) != group {
                host.set_patrol_group(unit, group);
            }
            points.push(unit);
            host.set_points(group, &points);
        } else {
            result = 3;
        }
    }
    result
}

/// `Save` (0x160ce4): the id, the point unit ids, the loop flag; from save 0.254 the town flag and the id counter.
/// The first write error.
pub fn save(record: PatrolSave, major: u32, minor: u32, host: &mut dyn PatrolGroupHost) -> i32 {
    let PatrolSave { fields: f, ids, next_id } = record;
    let mut result = host.write_u32(f.id);
    if result != OK {
        return result;
    }
    result = host.write_u32(ids.len() as u32);
    if result != OK {
        return result;
    }
    for id in ids {
        if result != OK {
            break;
        }
        result = host.write_u32(id);
    }
    if result == OK {
        result = host.write_bool(f.is_loop);
    }
    if result == OK && host.live_state(major, minor) {
        result = host.write_bool(f.is_town_patrol);
        if result == OK {
            result = host.write_u32(next_id);
        }
    }
    result
}

// ---- the group's state (stored in an Arena<PatrolGroupId, EeUnitsPatrolGroup>)

/// A patrol group: its reference count (`UReferenceCounter`'s, 1 when made), its points (unit handles; between a
/// load and `RepairPointers` the saved ids in their place) and its fields.
#[derive(Debug, Default)]
pub struct EeUnitsPatrolGroup {
    refs: u64,
    points: Vec<u64>,
    fields: GroupFields,
}

/// Arena of live patrol groups addressed by generational [`PatrolGroupId`].
#[derive(Debug, Default)]
pub struct PatrolGroups {
    next_id: u32,
    arena: Arena<PatrolGroupId, EeUnitsPatrolGroup>,
}

impl PatrolGroups {
    /// Creates an empty patrol-group arena.
    pub fn new() -> Self {
        Self { arena: Arena::new(), next_id: 0 }
    }

    fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = id.wrapping_add(1);
        id
    }

    /// Inserts a patrol group into the arena and returns its [`PatrolGroupId`].
    pub fn alloc(&mut self, group: EeUnitsPatrolGroup) -> PatrolGroupId {
        self.arena.insert(group)
    }

    /// Looks up a live patrol group by [`PatrolGroupId`].
    pub fn get(&self, id: PatrolGroupId) -> Option<&EeUnitsPatrolGroup> {
        self.arena.get(id)
    }

    /// Looks up a live patrol group by its transitional `u64` handle.
    pub fn get_raw(&self, raw: u64) -> Option<&EeUnitsPatrolGroup> {
        self.arena.get(PatrolGroupId::from_raw(raw)?)
    }

    /// Mutably looks up a live patrol group by its transitional `u64` handle.
    pub fn get_raw_mut(&mut self, raw: u64) -> Option<&mut EeUnitsPatrolGroup> {
        self.arena.get_mut(PatrolGroupId::from_raw(raw)?)
    }

    /// Removes a patrol group by its transitional `u64` handle.
    pub fn remove_raw(&mut self, raw: u64) -> Option<EeUnitsPatrolGroup> {
        self.arena.remove(PatrolGroupId::from_raw(raw)?)
    }

    /// Number of live patrol groups.
    pub fn len(&self) -> usize {
        self.arena.len()
    }

    /// Returns `true` if no patrol groups are live.
    pub fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Clears all patrol groups.
    pub fn clear(&mut self) {
        self.arena.clear();
        self.reset_ids();
    }

    /// `ResetIDs` (0x160cdc): restart the counter without retiring any
    /// groups still held by the outgoing world.
    pub(super) fn reset_ids(&mut self) {
        self.next_id = 0;
    }
}

/// Pin a matching route before releasing the same roster it was selected from.
struct RetainRoute<F>(F);

impl<F: FnOnce(&crate::World) -> Option<PatrolGroupId>> PlayerMutation for RetainRoute<F> {
    type Output = Option<PatrolGroupId>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let id = self.0(world)?;
        world.patrol_groups_mut().arena.get_mut(id).expect("live patrol group handle").retain();
        Some(id)
    }
}

pub(crate) fn reference_matching(select: impl FnOnce(&crate::World) -> Option<PatrolGroupId>) -> Option<PatrolGroupId> {
    RetainRoute(select).apply()
}

/// The route stays visible while its points detach. Reentrant releases
/// can still wrap the counter, but cannot retire it twice.
struct ReleaseRoute(PatrolGroupId);

impl PlayerMutation for ReleaseRoute {
    type Output = Option<Vec<u64>>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let routes = world.patrol_groups_mut();
        let route = routes.arena.get_mut(self.0).expect("live patrol group handle");
        route.refs = route.refs.wrapping_sub(1);
        if route.refs != 0 {
            return None;
        }
        let points = route.points.clone();
        if points.is_empty() {
            routes.arena.remove(self.0);
        }
        Some(points)
    }
}

struct RetireRoute(PatrolGroupId);

impl PlayerMutation for RetireRoute {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        world.patrol_groups_mut().arena.remove(self.0).expect("live patrol group handle");
    }
}

/// New lone patrols create their first path point using the player ID
/// from the same roster that owns the new route.
pub(super) struct NewLone(pub u64);

impl NewLone {
    fn allocate(self, world: &mut crate::World) -> (u64, u32) {
        let route = new_group_in(world.patrol_groups_mut());
        let owner = world.player_by_handle(self.0).map_or(0, crate::world::Player::raw_id);
        (route, owner)
    }
}

#[cfg(not(test))]
impl super::player_native::PlayerMutation for NewLone {
    type Output = (u64, u32);
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        self.allocate(world)
    }
}

pub(super) fn new_group_in(pg: &mut PatrolGroups) -> u64 {
    let g = EeUnitsPatrolGroup {
        refs: 1,
        points: Vec::new(),
        fields: GroupFields { id: pg.take_id(), is_loop: false, is_town_patrol: false },
    };
    pg.alloc(g).to_raw()
}

/// `Reference()`
pub fn reference(group: u64) {
    reference_matching(|_| PatrolGroupId::from_raw(group)).expect("live patrol group handle");
}

/// `Dereference()`: at 0 the destructor's body (`~EEPPatrolGroup`), then the object freed; true when freed. A
/// reference given back while the body runs (a point's `SetPatrolGroup(NULL)`) wraps the count past 0, as the
/// original's `unsigned long` did, and frees nothing.
pub fn dereference(group: u64, host: &mut dyn PatrolGroupHost) -> bool {
    let id = PatrolGroupId::from_raw(group).expect("live patrol group handle");
    let Some(points) = ReleaseRoute(id).apply() else { return false };
    if !points.is_empty() {
        // Use a snapshot as SetPatrolGroup and Kill may re-enter the group.
        // The original list stays readable until the final callback returns.
        detach_points(points, host);
        RetireRoute(id).apply();
    }
    true
}

impl EeUnitsPatrolGroup {
    pub(super) fn retain(&mut self) {
        self.refs = self.refs.wrapping_add(1);
    }

    #[allow(clippy::unnecessary_cast)] // c_ulong is 64 bits off Windows
    pub(super) fn snapshot(&self, world: &crate::World) -> PatrolSave {
        let units = world.units();
        PatrolSave {
            fields: self.fields,
            ids: self.points.iter().map(|&p| units.get_by_handle(p).map_or(0, |u| u.rts.mUnitID as u32)).collect(),
            next_id: world.patrol_groups().next_id,
        }
    }

    pub fn closest(&self, units: &crate::world::unit::Units, [x, y]: [i32; 2]) -> u64 {
        nearest_by(&self.points, |handle| {
            let location = units.get_by_handle(handle).map_or([0.0; 2], |unit| {
                let m = &unit.physical_model.location.m;
                [m[0][3], m[1][3]]
            });
            crate::units::u12a_small::distance_squared_to_tile(location, x, y)
        })
    }

    pub(super) fn adjacent_to(&self, units: &crate::world::unit::Units, unit: u64, forward: bool) -> u64 {
        self.neighbor(units, unit, if forward { Direction::Next } else { Direction::Previous })
    }

    fn neighbor(&self, units: &crate::world::unit::Units, unit: u64, direction: Direction) -> u64 {
        let index = (!self.points.is_empty() && unit != 0).then(|| {
            point_index(&self.points, unit, || {
                let tile = units.get_by_handle(unit).map_or([0, 0], |u| [u.rts.mTileX, u.rts.mTileY]);
                self.closest(units, tile)
            })
        });
        adjacent(&self.points, index, direction, || self.fields.is_loop)
    }

    /// `mID`
    pub fn id(&self) -> u32 {
        self.fields.id
    }
    /// `mIsLoop`
    pub fn is_loop(&self) -> bool {
        self.fields.is_loop
    }
    /// `mIsTownPatrol`
    pub fn is_town_patrol(&self) -> bool {
        self.fields.is_town_patrol
    }
    #[cfg(test)]
    pub(super) fn for_test(points: Vec<u64>) -> Self {
        Self { points, ..Default::default() }
    }

    /// `mPatrolPoints` (unit handles)
    pub fn points(&self) -> &[u64] {
        &self.points
    }
}

/// Keep the loaded point IDs out of the route while repairing pointers.
/// Each repaired prefix becomes visible before resolving the next ID.
struct TakePoints(u64);
impl PlayerMutation for TakePoints {
    type Output = Vec<u64>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let route = world.patrol_groups_mut().get_raw_mut(self.0).expect("live patrol group handle");
        std::mem::take(&mut route.points)
    }
}

fn remove_first(points: &mut Vec<u64>, unit: u64) -> bool {
    if let Some(i) = points.iter().position(|&p| p == unit) {
        points.remove(i);
    }
    points.is_empty()
}

struct RemovePoint {
    group: u64,
    unit: u64,
}
impl PlayerMutation for RemovePoint {
    type Output = bool;
    fn apply_in(self, world: &mut crate::World) -> bool {
        let route = world.patrol_groups_mut().get_raw_mut(self.group).expect("live patrol group handle");
        remove_first(&mut route.points, self.unit)
    }
}

struct SetPoints<'a> {
    group: u64,
    points: Option<&'a [u64]>,
    close: bool,
}
impl PlayerMutation for SetPoints<'_> {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        let route = world.patrol_groups_mut().get_raw_mut(self.group).expect("live patrol group handle");
        if let Some(points) = self.points {
            route.points.clear();
            route.points.extend_from_slice(points);
        }
        route.fields.is_loop |= self.close;
    }
}

pub fn set_group_points(group: u64, points: &[u64]) {
    SetPoints { group, points: Some(points), close: false }.apply();
}
struct LoadFields {
    group: u64,
    fields: GroupFields,
    floor: u32,
}
impl PlayerMutation for LoadFields {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        let routes = world.patrol_groups_mut();
        routes.get_raw_mut(self.group).expect("live patrol group handle").fields = self.fields;
        routes.next_id = routes.next_id.max(self.floor);
    }
}

/// `kUnitTypePathPoint`
#[cfg(not(test))]
const UNIT_TYPE_PATH_POINT: u16 = 0xdf;

/// Unit `unit`'s arena record (`f` over it; the default for none).
#[cfg(not(test))]
fn with_unit_or<R: Default>(unit: u64, f: impl FnOnce(&crate::world::unit::Unit) -> R) -> R {
    crate::units::rec::with_unit(unit, f).unwrap_or_default()
}

/// A town edit keeps its own ordered points until the next creation callback.
/// Creation can modify a route, so the insert always uses the post-callback
/// generation and returns the committed order to the edit.
#[derive(Default)]
struct RouteEdit {
    fields: GroupFields,
    points: Vec<u64>,
}

struct InsertPoint {
    group: u64,
    after: u64,
    unit: u64,
    editing: bool,
}
impl PlayerMutation for InsertPoint {
    type Output = Option<RouteEdit>;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let route = world.patrol_groups().get_raw(self.group).expect("live patrol group");
        let count = route.points.len();
        let index = if self.after == 0 {
            count
        } else {
            let at = point_index(&route.points, self.after, || {
                let tile = world.units().get_by_handle(self.after).map_or([0, 0], |u| [u.rts.mTileX, u.rts.mTileY]);
                route.closest(world.units(), tile)
            });
            (at + 1).min(count)
        };
        let route = world.patrol_groups_mut().get_raw_mut(self.group).expect("live patrol group");
        route.points.insert(index, self.unit);
        self.editing.then(|| RouteEdit { fields: route.fields, points: route.points.clone() })
    }
}

#[cfg(not(test))]
#[derive(Default)]
struct Ffi {
    file: u64,
    edit: Option<RouteEdit>,
}

#[cfg(not(test))]
impl Ffi {
    fn file(&self) -> ee_base::fs::cppfile::CppFile {
        ee_base::fs::cppfile::CppFile(self.file as usize as *mut std::ffi::c_void)
    }
}

#[cfg(not(test))]
impl PatrolGroupHost for Ffi {
    fn points(&mut self, _: u64) -> Vec<u64> {
        self.edit.as_ref().expect("town edit").points.clone()
    }
    fn set_points(&mut self, group: u64, points: &[u64]) {
        set_group_points(group, points);
        if let Some(edit) = &mut self.edit {
            edit.points.clear();
            edit.points.extend_from_slice(points);
        }
    }
    fn insert_created(&mut self, group: u64, (unit, after): (u64, u64)) {
        self.edit = InsertPoint { group, after, unit, editing: self.edit.is_some() }.apply();
    }
    fn take_points(&mut self, group: u64) -> Vec<u64> {
        TakePoints(group).apply()
    }
    fn remove_point(&mut self, group: u64, unit: u64) -> bool {
        RemovePoint { group, unit }.apply()
    }
    fn close_route(&mut self, group: u64, points: &[u64]) {
        SetPoints { group, points: Some(points), close: true }.apply();
    }
    fn fields(&mut self, _: u64) -> GroupFields {
        self.edit.as_ref().expect("town edit").fields
    }
    fn make_loop(&mut self, group: u64) {
        SetPoints { group, points: None, close: true }.apply();
    }
    fn load_fields(&mut self, group: u64, fields: GroupFields, next_id_floor: u32) {
        LoadFields { group, fields, floor: next_id_floor }.apply();
    }
    fn unit_tile(&mut self, unit: u64) -> (i64, i64) {
        // `GetTileX()`, `GetTileY()`
        with_unit_or(unit, |u| (u.rts.mTileX as i64, u.rts.mTileY as i64))
    }
    fn distance_squared_to_tile(&mut self, unit: u64, x: i64, y: i64) -> f32 {
        // the unit's location's squared distance to the tile's centre
        let m = with_unit_or(unit, |u| u.physical_model.location.m);
        crate::units::u12a_small::distance_squared_to_tile([m[0][3], m[1][3]], x as i32, y as i32)
    }
    fn tile_at(&mut self, x: f32, y: f32, probe: u64) -> (f32, bool) {
        // the map's tile at ((long)x, (long)y): its height; whether it `HasUnit(probe)` (AddPoint's first point)
        crate::units::rec::MapSource::Active(0)
            .read(|_, m| {
                m.tile(x as i32 as i64, y as i32 as i64)
                    .map_or((0.0, false), |tile| (tile.height(), probe != 0 && tile.has_unit(probe)))
            })
            .unwrap_or((0.0, false))
    }
    fn create_point(&mut self, group: u64, x: f32, y: f32, player: u32) -> u64 {
        // a path point of the player's at the point (`CreateUnit`), its complex unit, its group set
        // `CreateUnit` of `gUnitClassTable[kUnitTypePathPoint]` at ((long)x, (long)y) for the player
        let tile = [x as i32, y as i32];
        let created = crate::units::uck_dispatch::game::create_from_slot(
            crate::ids::ClassId::new(UNIT_TYPE_PATH_POINT),
            tile,
            player as i32,
        )
        .unwrap_or_else(|| crate::units::uck_dispatch::game::create_unit(0, 0, tile, player as i32, false))
            as u64;
        let unit = crate::units::rec::complex_handle(created);
        self.set_patrol_group(unit, group);
        unit
    }
    fn set_patrol_group(&mut self, unit: u64, group: u64) {
        crate::units::cu_world::set_patrol_group(&mut crate::units::cu_body::game::Game::default(), unit, group);
    }
    fn patrol_group_of(&mut self, unit: u64) -> u64 {
        with_unit_or(unit, |u| u.complex.mPatrolGroup.map_or(0, PatrolGroupId::to_raw))
    }
    fn kill_unit(&mut self, unit: u64, kill: bool) {
        if kill {
            // SAFETY: a live unit's `Kill(true)`
            crate::units::unit_calls::game::kill(unit, true, false, false);
        }
        crate::units::player_units::kill_unit(crate::units::player_units::Roster::OwnerOf(unit), unit, false);
    }
    fn remove_from_player(&mut self, unit: u64, group: u64) {
        use super::player_lists::{with_lists_mut, PlayerList};
        with_lists_mut(super::player_units::Roster::OwnerOf(unit), |lists| {
            lists.remove(PlayerList::Patrols, group);
        });
        // Removing a route releases its reference even if it was already absent.
        game_dereference(group);
    }
    fn try_select(&mut self, player: u64, unit: u64, flag: bool) -> bool {
        crate::units::selection::try_select_unit(&mut crate::units::group_host::GameGroups, player, unit, flag)
    }
    fn find_unit(&mut self, id: u32) -> u64 {
        crate::units::player_units::UnitQuery::WorldComplex(id).read(|_, h| h).unwrap_or_default()
    }
    fn live_state(&mut self, major: u32, minor: u32) -> bool {
        crate::save_versions::EESaveHasLiveState(major, minor)
    }
    fn write_u32(&mut self, value: u32) -> i32 {
        ee_base::fs::FsWrite::write_u32(&mut self.file(), value)
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.file().write_bool(value)
    }
    fn read_u32(&mut self, value: &mut u32) -> i32 {
        ee_base::fs::FsFile::read_u32(&mut self.file(), value)
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        self.file().read_bool(value)
    }
}

/// `SetPatrolPoints`'s tiles for the group of player `player`.
#[cfg(not(test))]
pub(crate) fn game_set_points(group: u64, pairs: &[(i64, i64)], player: u64) {
    use super::player::PlayerQuery;
    struct TownRoute(u64);
    impl PlayerQuery for TownRoute {
        type Output = (u32, RouteEdit);
        fn read(self, world: &crate::World, owner: u64) -> Self::Output {
            let id = world.player_by_handle(owner).map_or(0, crate::world::Player::raw_id);
            let route = world
                .patrol_groups()
                .get_raw(self.0)
                .map(|g| RouteEdit { fields: g.fields, points: g.points.clone() })
                .unwrap_or_default();
            (id, route)
        }
    }
    let (id, route) = TownRoute(group).query(player);
    set_points(group, pairs, id, &mut Ffi { file: 0, edit: Some(route) });
}

/// `Dereference()` (the last one detaches and kills the points and frees the group)
#[cfg(not(test))]
pub fn game_dereference(group: u64) {
    dereference(group, &mut Ffi::default());
}

/// A town owns the initial reference, and the owner's patrol list retains
/// the second one. Neither reference is observable before both are installed.
pub(crate) struct TownPatrol(pub u64);

impl TownPatrol {
    fn attach(self, world: &mut crate::World) -> PatrolGroupId {
        use super::player_lists::PlayerList;
        let groups = world.patrol_groups_mut();
        let fields = GroupFields { id: groups.take_id(), is_town_patrol: true, is_loop: false };
        let route = groups.alloc(EeUnitsPatrolGroup { refs: 2, points: Vec::new(), fields });
        let owner = world.player_by_handle_mut(self.0).expect("live town owner");
        let lists = owner.lists.as_deref_mut().expect("live player lists");
        lists[PlayerList::Patrols].push(route.to_raw());
        route
    }
}

#[cfg(not(test))]
impl super::player_native::PlayerMutation for TownPatrol {
    type Output = PatrolGroupId;
    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        self.attach(world)
    }
}

/// `AddPoint(point, player)`
#[cfg(not(test))]
pub fn game_add_point(group: u64, x: f32, y: f32, player: u32) {
    use super::group_obj::GroupHost;
    // Read both endpoints with the active tile before creating a point.
    let (last, height, close) = super::group_host::GameGroups.inspect(|world, _| {
        let groups = world.patrol_groups();
        let first = groups.get_raw(group).and_then(|r| r.points.first().copied()).unwrap_or(0);
        let tile = crate::units::rec::MapSource::Active(0)
            .select(world)
            .and_then(|map| map.tile(x as i32 as i64, y as i32 as i64));
        (
            last_in(groups, group),
            tile.map_or(0.0, |t| t.height()),
            first != 0 && tile.is_some_and(|t| t.has_unit(first)),
        )
    });
    let mut host = Ffi::default();
    if close {
        host.make_loop(group);
    } else {
        insert_point(group, [x, y, height], player, last, &mut host);
    }
}

/// `InsertPatrolPointAt(point, player, after)`
#[cfg(not(test))]
pub fn game_insert_at(group: u64, x: f32, y: f32, player: u32, after: u64) {
    insert_point_at(group, x, y, player, after, &mut Ffi::default());
}

/// `GetLast()` (0: none)
#[cfg(not(test))]
pub(super) fn last_in(groups: &PatrolGroups, group: u64) -> u64 {
    groups.get_raw(group).and_then(|g| g.points.last().copied()).unwrap_or(0)
}

/// `RemoveUnit(unit)` (the last point gone releases the group from its player)
#[cfg(not(test))]
pub fn game_remove(group: u64, unit: u64) {
    remove_unit(group, unit, &mut Ffi::default());
}

/// `Load(major, minor, file)`: the first read error
#[cfg(not(test))]
pub fn game_load(major: u32, minor: u32, file: u64) -> (u64, i32) {
    RestoredRoute::read(GroupFields::default(), major, minor, &mut Ffi { file, edit: None }).apply()
}

/// `Save(major, minor, file)`: the first write error
#[cfg(not(test))]
pub fn game_save(record: PatrolSave, major: u32, minor: u32, file: u64) -> i32 {
    save(record, major, minor, &mut Ffi { file, edit: None })
}

/// `RepairPointers()`: 3 at the first id with no unit
#[cfg(not(test))]
pub fn game_repair(group: u64) -> i32 {
    repair_pointers(group, &mut Ffi::default())
}

#[cfg(test)]
#[path = "patrol_group_tests.rs"]
mod tests;
