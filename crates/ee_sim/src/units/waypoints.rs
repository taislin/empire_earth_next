//! A complex unit owns its waypoint deque and distance totals. Path changes update
//! the main goal queue before handing control to the movement action.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::{
    goal_obj::{GoalCall, GoalLink},
    rust_goal::GoalAction,
    step::UnitStep,
};
use std::collections::VecDeque;

use ee_base::math::um;

/// One waypoint (`EEComplexUnitWaypoint`, 20 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsWaypoint {
    /// `mLocation`
    pub location: [f32; 3],
    /// `mDistance`: the path's length up to this waypoint
    pub distance: f32,
    /// `mStartDistance`: the path's length up to the waypoint before
    pub start_distance: f32,
}

/// The deque (`std::deque<EEComplexUnitWaypoint>` until this round).
#[derive(Clone, Debug, Default)]
pub struct EeUnitsWaypoints {
    list: VecDeque<EeUnitsWaypoint>,
}

/// `kGoalHealUnit`; `kMovementSea`; `kPathSpeedScale` (0x446dbc)
#[cfg_attr(test, allow(dead_code))]
const GOAL_HEAL_UNIT: u8 = 15;
#[cfg_attr(test, allow(dead_code))]
const MOVEMENT_SEA: u8 = 4;
const PATH_SPEED_SCALE: f32 = 5.0;

/// `UMCeil`: rounds to nearest, then up when that went down.
pub fn um_ceil(v: f32) -> i32 {
    let r = um::lrintf(v);
    if (r as f32) < v {
        r.wrapping_add(1)
    } else {
        r
    }
}

/// `ShouldMoveToNextAutoWaypoint`'s waypoint limit for a far path: two region sizes, a sea unit's one (scaled by
/// its formation rank when it has one).
pub fn auto_waypoint_limit(sea: bool, region_size: i32, formation_rank: i32) -> i32 {
    if !sea {
        return region_size.wrapping_mul(2);
    }
    if formation_rank != 0 {
        um_ceil(formation_rank as f32 / PATH_SPEED_SCALE * region_size as f32)
    } else {
        region_size
    }
}

/// `SetGroupPathGoals`' skip of the path's first points near the start sector: `near(i)` whether point `i`'s
/// sector's centre is within one of the start's (at most three skipped); the points kept.
pub fn skip_near_start(path: &[[f32; 3]], near: &mut dyn FnMut(usize) -> bool) -> Vec<[f32; 3]> {
    let mut out = Vec::with_capacity(path.len());
    let mut skip = true;
    let mut skipped = 0;
    for (i, p) in path.iter().enumerate() {
        if skip {
            if skipped >= 3 {
                skip = false;
            } else if near(i) {
                skipped += 1;
            } else {
                skip = false;
            }
        }
        if !skip {
            out.push(*p);
        }
    }
    out
}

impl EeUnitsWaypoints {
    pub fn len(&self) -> usize {
        self.list.len()
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
    pub fn get(&self, i: usize) -> Option<&EeUnitsWaypoint> {
        self.list.get(i)
    }
    pub fn front(&self) -> Option<&EeUnitsWaypoint> {
        self.list.front()
    }
    pub fn back(&self) -> Option<&EeUnitsWaypoint> {
        self.list.back()
    }
    pub fn push_back(&mut self, w: EeUnitsWaypoint) {
        self.list.push_back(w);
    }
    pub fn pop_front(&mut self) -> Option<EeUnitsWaypoint> {
        self.list.pop_front()
    }
    pub fn pop_back(&mut self) -> Option<EeUnitsWaypoint> {
        self.list.pop_back()
    }
    pub fn clear(&mut self) {
        self.list.clear();
    }
    pub fn locations(&self) -> Vec<[f32; 3]> {
        self.list.iter().map(|w| w.location).collect()
    }

    /// `AddWaypoint`'s element: the step from the last waypoint (or `from`, the unit's location, for the first),
    /// its length summed in the original's order.
    pub fn add(&mut self, at: [f32; 3], from: [f32; 3]) {
        let (start, origin) = match self.list.back() {
            Some(last) => (last.distance, last.location),
            None => (0.0, from),
        };
        let (dx, dy, dz) = (at[0] - origin[0], at[1] - origin[1], at[2] - origin[2]);
        let step = (dx * dx + dy * dy + dz * dz).sqrt();
        let distance = if self.list.is_empty() { step } else { start + step };
        self.list.push_back(EeUnitsWaypoint { location: at, distance, start_distance: start });
    }

    /// `GetPathStart`: the first waypoint and the remaining length.
    pub fn path_start(&self) -> Option<([f32; 3], f32)> {
        let first = self.list.front()?;
        let last = self.list.back()?;
        Some((first.location, last.distance - first.start_distance))
    }

    /// `GetSecondWaypoint`
    pub fn second(&self) -> Option<[f32; 3]> {
        self.list.get(1).map(|w| w.location)
    }
}

impl std::ops::Index<usize> for EeUnitsWaypoints {
    type Output = EeUnitsWaypoint;

    fn index(&self, i: usize) -> &EeUnitsWaypoint {
        &self.list[i]
    }
}

/// `SnapLastWaypoint`'s goal kinds: location, attack unit, build/repair, 6, load transport, load garrison.
pub fn snaps_to_goal(kind: u8) -> bool {
    !(kind == 0 || (kind > 2 && kind != 4 && (kind <= 5 || (kind > 7 && kind != 12))))
}

/// `TakePath`'s first index skipped from the end: 2 when the path's last point is on the unit's tile.
pub fn take_path_skip(tile: (i64, i64), path: &[[f32; 3]]) -> usize {
    match path.last() {
        Some(p) if path.len() > 1 && tile.0 == um::floor(p[0]) as i64 && tile.1 == um::floor(p[1]) as i64 => 2,
        _ => 1,
    }
}

/// The naval citizens' and priests' `AdjustPath`: when smoothing, every `step`-th point and both ends.
pub fn thin_path(path: &[[f32; 3]], step: i32) -> Vec<[f32; 3]> {
    let n = path.len() as i32;
    (0..n).filter(|&i| i == n - 1 || i == 0 || i % step == 0).map(|i| path[i as usize]).collect()
}

/// `EEPathManager::MergeWaypoints`: when one of the waypoints (last first) lies on a tile of `path`, the waypoints
/// after it appended.
pub fn merge(path: &mut Vec<[f32; 3]>, waypoints: &[[f32; 3]]) {
    let pts: Vec<crate::astar::path_splice::EePathPoint> =
        path.iter().map(|p| crate::astar::path_splice::EePathPoint { x: p[0], y: p[1], z: p[2] }).collect();
    let wps: Vec<crate::astar::path_splice::EePathPoint> =
        waypoints.iter().map(|p| crate::astar::path_splice::EePathPoint { x: p[0], y: p[1], z: p[2] }).collect();
    if let Some(found) = crate::astar::path_splice::merge_waypoints(&pts, &wps) {
        path.extend_from_slice(&waypoints[found + 1..]);
    }
}

enum PathRemoval {
    Next,
    All,
}

/// Removing a waypoint resets collision resolution even for a missing path.
fn take_waypoints(unit: &mut crate::world::Unit, removal: PathRemoval) -> bool {
    unit.complex.mCollisionResolutionCount = 0.;
    let Some(list) = unit.waypoints.as_deref_mut() else {
        return false;
    };
    match removal {
        PathRemoval::Next => list.pop_front().is_some(),
        PathRemoval::All => {
            list.clear();
            true
        }
    }
}

/// A path adjustment finishes before its points are appended. No callbacks
/// run between points, so distance accumulation uses one origin and one map.
enum PathEdit<'a> {
    Add { at: [f32; 3], snap: bool },
    AppendReversed(&'a [[f32; 3]]),
    SnapLast([f32; 3]),
    Remove(PathRemoval),
    ClearCollision { require_arrival: bool },
}

impl PathEdit<'_> {
    fn apply(self, unit: &mut crate::world::Unit, border: Option<(i32, i32, i32)>) -> bool {
        let m = &unit.physical_model.location.m;
        let from = [m[0][3], m[1][3], m[2][3]];
        let append = |list: &mut EeUnitsWaypoints, at: [f32; 3], snap: bool| {
            if !snap {
                if let Some((a, b, c)) = border {
                    let (x, y) = (um::floor(at[0]), um::floor(at[1]));
                    if x + y == a || y - x == c || x + y == b || x - y == c {
                        return;
                    }
                }
            }
            list.add(at, from);
        };
        match self {
            Self::Remove(removal) => return take_waypoints(unit, removal),
            Self::ClearCollision { require_arrival } => {
                if require_arrival && !unit.complex.mHasArrived {
                    return false;
                }
                unit.complex.mCollisionState = 0;
            }
            Self::Add { at, snap } => {
                if let Some(list) = unit.waypoints.as_deref_mut() {
                    append(list, at, snap);
                }
            }
            Self::AppendReversed(points) => {
                if let Some(list) = unit.waypoints.as_deref_mut() {
                    for &point in points.iter().rev() {
                        append(list, point, false);
                    }
                }
            }
            Self::SnapLast(at) => {
                let Some(list) = unit.waypoints.as_deref_mut() else { return false };
                let Some(last) = list.back() else { return false };
                if um::floor(last.location[0]) == um::floor(at[0]) && um::floor(last.location[1]) == um::floor(at[1]) {
                    // The original pops before testing the replacement against the map edge.
                    list.pop_back();
                    append(list, at, false);
                }
            }
        }
        true
    }
}

enum Snap {
    Location(GoalCall),
    Ready(Option<GoalCall>),
}

impl Snap {
    fn prepare(world: &crate::World, unit: u64, taken: bool) -> Self {
        let Some(u) = world.units().get_by_handle(unit) else { return Self::Ready(None) };
        let link = GoalLink::read(world, u.complex.mGoalState);
        if link.record.is_some_and(|g| snaps_to_goal(g.kind)) && u.waypoints.as_deref().is_some_and(|l| !l.is_empty()) {
            Self::Location(link.prepare(GoalAction::Location))
        } else {
            Self::Ready((taken && link.handle != 0).then(|| link.prepare(GoalAction::PathTaken)))
        }
    }
}

impl UnitStep<'_> {
    pub(super) fn drop_path(&mut self) {
        self.edit_path(PathEdit::Remove(PathRemoval::All));
    }

    fn edit_path(&mut self, edit: PathEdit<'_>) -> bool {
        // The published map may differ from a newly allocated editor map.
        let border = match edit {
            PathEdit::Add { snap: false, .. } | PathEdit::AppendReversed(_) | PathEdit::SnapLast(_) => {
                crate::world::WorldView::from_world(self.world).and_then(|view| view.map()).map(|map| {
                    let f = &map.as_map().rts;
                    (f.mL195608, f.mL19560C, f.mL195610)
                })
            }
            _ => None,
        };
        let Some(u) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) else {
            return matches!(edit, PathEdit::ClearCollision { require_arrival: false });
        };
        edit.apply(u, border)
    }

    fn finish_snap(mut self, at: [f32; 3], taken: bool) -> Option<GoalCall> {
        self.edit_path(PathEdit::SnapLast(at));
        if !taken {
            return None;
        }
        let id = self.world.units().get(self.key?)?.complex.mGoalState?;
        Some(GoalLink::read(self.world, Some(id)).prepare(GoalAction::PathTaken))
    }
}

#[cfg(not(test))]
pub use game::*;

/// Scan the contiguous on-map part of the path. Stop at the first point
/// needing a closest-tile callback, which must run outside the map borrow.
fn scan_tiles(points: &[[f32; 3]], index: &mut usize, target: (i64, i64), on_map: impl Fn(i64, i64) -> bool) -> bool {
    while let Some(point) = points.get(*index) {
        let tile = (i64::from(um::floor(point[0])), i64::from(um::floor(point[1])));
        if !on_map(tile.0, tile.1) {
            break;
        }
        if tile == target {
            return true;
        }
        *index += 1;
    }
    false
}

#[derive(Clone, Copy)]
pub(crate) enum WaypointSource {
    Group(Option<u64>),
    Individual { forced: bool },
}

/// Each inserted goal may change the unit's current command. Resolve its
/// argument afresh. Group paths recheck the original goal on each insertion,
/// while individual paths retain the flag from the start of the request.
fn waypoint_flags(world: &crate::World, unit: u64, source: WaypointSource) -> (bool, bool) {
    let goals = world.goals();
    let arg = world
        .units()
        .get_by_handle(unit)
        .and_then(|u| u.complex.mGoalState)
        .and_then(|id| goals.get(id))
        .is_some_and(|g| g.b1c);
    let forced = match source {
        WaypointSource::Individual { forced } => forced,
        WaypointSource::Group(original) => matches!(
            original.and_then(|g| goals.kind_state(g)),
            Some(crate::world::goal::GoalKind::Location(l)) if l.forced_move
        ),
    };
    (arg, forced)
}

/// Group route insertion can invoke order callbacks. Plan from the old
/// queue, release the owner for insertion, then inspect the resulting front.
struct GroupPath<'a> {
    map: Option<&'a crate::astar::cm::EeAStarCmRecord>,
    path: &'a [[f32; 3]],
}

struct Route {
    keep_attack: bool,
    original: Option<u64>,
    points: Vec<[f32; 3]>,
}

fn sector_at(map: Option<&crate::astar::cm::EeAStarCmRecord>, x: i64, y: i64) -> u64 {
    let Some(r) = map else { return 0 };
    match r.sector_index(x as i32, y as i32) {
        Some(i) => {
            r.tables().tables[crate::astar::cm::EeAStarCmTable::PathSectors as usize].get(i).copied().unwrap_or(0)
        }
        None => 0,
    }
}
fn sector_center(world: &crate::World, h: u64) -> (i64, i64) {
    world.areas().sector(h).map_or((0, 0), |s| (s.center.x as i64, s.center.y as i64))
}
fn distance_squared(a: (i64, i64), b: (i64, i64)) -> i64 {
    let (dx, dy) = ((a.0 - b.0) as i32, (a.1 - b.1) as i32);
    i64::from(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)))
}

impl crate::units::dop_records::RecordUpdate for GroupPath<'_> {
    type Output = Option<Route>;
    fn apply(self, world: &mut crate::World, unit: u64) -> Option<Route> {
        use crate::units::location::{PathEdit, GOAL_LOCATION};
        let view = crate::world::UnitView::from_world_handle(world, unit).expect("a live unit");
        let (tx, ty) = view.tile_xy();
        if view.hit_points() < 1 || view.complex_fields().mIsDisabled || view.tile_in(world).is_none() {
            return None;
        }
        let goal = view.goal_handle();
        let base = world.goals().get_raw(goal);
        let kind = base.map_or(0, |g| g.kind);
        let attack = kind == crate::combat::goal_dispatch::GOAL_ATTACK_UNIT;
        let keep_attack = attack && base.is_some_and(|g| !g.b1c);
        let original = (kind == GOAL_LOCATION).then_some(goal);
        if !attack
            && original.is_none()
            && kind != GOAL_HEAL_UNIT
            && view.command_type() != crate::units::location::ACTION_IDLE as u32
        {
            return None;
        }
        if let Some(goal) = original {
            PathEdit::GroupState(3).apply_in(world.goals_mut(), goal);
        }
        let q = world.units().get_by_handle(unit)?.owned_goal_queue(0)?;
        if keep_attack {
            if q.len() < 2 {
                return None;
            }
        } else if crate::units::goals::auto_waypoint_in(world.goals(), *q.goals.last()?) {
            return None;
        }
        let points = if self.path.len() >= 2 {
            let center = sector_center(world, sector_at(self.map, tx, ty));
            skip_near_start(self.path, &mut |i| {
                let p = self.path[i];
                let sector = sector_at(self.map, i64::from(um::floor(p[0])), i64::from(um::floor(p[1])));
                distance_squared(center, sector_center(world, sector)) < 2
            })
        } else {
            Vec::new()
        };
        Some(Route { keep_attack, original, points })
    }
}

struct ResumeRoute {
    replaced: bool,
}
impl crate::units::dop_records::RecordUpdate for ResumeRoute {
    type Output = bool;
    fn apply(self, world: &mut crate::World, unit: u64) -> bool {
        use crate::units::location::{movement_of, PathEdit, GOAL_LOCATION};
        let current = crate::units::goals::refresh_both_in(world, unit);
        if self.replaced {
            return true;
        }
        let Some(record) = world.goals().get_raw(current) else { return false };
        let Some(order) = movement_of(record) else { return false };
        let tile = |p: [f32; 3]| (um::floor(p[0]), um::floor(p[1]));
        let target = tile(order.location);
        let Some(u) = world.units().get_by_handle(unit) else { return false };
        if (u.rts.mTileX as i64, u.rts.mTileY as i64) == (i64::from(target.0), i64::from(target.1))
            || u.waypoints.as_deref().and_then(EeUnitsWaypoints::back).is_some_and(|p| tile(p.location) == target)
        {
            return false;
        }
        if record.kind == GOAL_LOCATION {
            PathEdit::GroupState(4).apply_in(world.goals_mut(), current);
        }
        true
    }
}

#[cfg(not(test))]
mod game {
    use super::*;
    use crate::astar::pm::{self, PathCall};
    use crate::units::cu_records::RecordQuery;
    use crate::units::dop_records::RecordUpdate;
    use crate::units::goal_obj::{self, GoalMutation};
    use crate::units::kinds::*;
    use crate::units::rec::{self, unit_view};
    use crate::world::RecordRead;

    /// Starting the action may change the unit's class. Resolve it afterwards.
    pub(crate) fn prepare_to_move(unit: u64) {
        crate::units::uai_fwd_view::start_action(unit, crate::units::location::ACTION_PREPARE_TO_MOVE);
        let class = crate::units::rec::unit_class_handle(unit);
        crate::units::uck_kinds::game::action_changed(class, unit);
    }

    #[derive(Clone, Copy)]
    enum Refresh {
        Always,
        ForNext,
    }

    impl RecordQuery for Refresh {
        type Value = (Option<crate::ids::PathRequestId>, usize);
        fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
            let Some(u) = world.units().get_by_handle(unit) else { return (None, 0) };
            let count = u.waypoints.as_deref().map_or(0, EeUnitsWaypoints::len);
            if matches!(self, Self::ForNext) && count > 1 {
                return (None, count);
            }
            let path = u
                .complex
                .mActiveGroup
                .and_then(|id| world.groups().get(id))
                .map_or(0, |group| crate::units::group_obj::path_for_member(group, u.rts.mUnitID));
            let pending = crate::ids::PathRequestId::from_raw(path)
                .filter(|&id| world.path_requests.get(id).is_some_and(|request| !request.r.done));
            (pending, count)
        }
    }

    /// `EEComplexUnit::RefreshPath`: complete the group's pending path, then
    /// the unit's own path when at most two waypoints remain.
    pub fn refresh_path(unit: u64) {
        let (pending, count) = Refresh::Always.live(unit);
        complete(unit, pending, count);
    }
    fn complete(unit: u64, pending: Option<crate::ids::PathRequestId>, count: usize) {
        let count = if let Some(request) = pending {
            let path = request.to_raw();
            pm::call(PathCall::CompleteAutoPath { request: path });
            // Completion can replace or clear the path.
            with_list(unit, |l| l.len()).unwrap_or(0)
        } else {
            count
        };
        if count <= 2 {
            pm::call(PathCall::CompletePath { unit });
        }
    }

    /// `gPathManager.IsPathDone(unit)`, `HasAutoPath(unit)`, `CancelPaths(unit, true)`
    pub fn is_path_done(unit: u64) -> bool {
        pm::call(PathCall::IsPathDone { unit }).flag()
    }
    pub fn has_auto_path(unit: u64) -> bool {
        pm::call(PathCall::HasAutoPath { unit }).flag()
    }
    pub fn cancel_paths(unit: u64) {
        pm::call(PathCall::CancelPaths { unit, auto_paths: true });
    }

    /// The current order is an automatic waypoint with a following goal.
    /// Run path manager callbacks before sampling the remaining path.
    pub(crate) fn can_advance_auto_path(unit: u64) -> bool {
        if !is_path_done(unit) || has_auto_path(unit) {
            return false;
        }
        // The archived region size can differ from the live influence map.
        let map = crate::astar::world_view::cm();
        CanAdvance(map).live(unit)
    }

    #[derive(Clone, Copy)]
    struct CanAdvance<'a>(Option<&'a crate::astar::cm::EeAStarCmRecord>);

    impl RecordQuery for CanAdvance<'_> {
        type Value = bool;
        fn resolve(self, world: &crate::World, unit: u64) -> bool {
            let Some(list) = world.units().get_by_handle(unit).and_then(|u| u.waypoints.as_deref()) else {
                return false;
            };
            let region_size = self.0.map_or(5, |cm| cm.archive_region_size());
            let n = list.len() as i32;
            if n <= region_size || n <= 0 {
                return n <= region_size;
            }
            let back = list.back().expect("a waypoint").location;
            let Some(u) = crate::world::UnitView::from_world_handle(world, unit) else { return false };
            let (tx, ty) = u.tile_xy();
            let from = sector_at(self.0, tx, ty);
            let to = sector_at(self.0, i64::from(um::floor(back[0])), i64::from(um::floor(back[1])));
            if from == 0 || to == 0 {
                return false;
            }
            let sea = u.class_in(world).is_some_and(|c| c.unit_class().fields.mDomains & MOVEMENT_SEA != 0);
            let rank = u.complex_fields().mFormationRank as i32;
            let limit = auto_waypoint_limit(sea, region_size, rank);
            n <= limit && distance_squared(sector_center(world, from), sector_center(world, to)) < 2
        }
    }

    /// Waypoint trigger checks may refresh the route before inspecting it.
    pub fn waypoint_step(unit: u64, check: crate::units::cls_condition::WaypointCheck) -> bool {
        use crate::units::cls_condition::WaypointCheck;
        let len = || with_list(unit, |l| l.len()).unwrap_or(0);
        let flag = match check {
            WaypointCheck::Empty => {
                let mut f = len() == 0;
                if f && (!has_auto_path(unit) || !is_path_done(unit)) {
                    refresh_path(unit);
                    f = len() == 0;
                }
                f
            }
            WaypointCheck::Next => {
                let (pending, count) = Refresh::ForNext.live(unit);
                if count <= 1 {
                    complete(unit, pending, count);
                }
                return count != 0 || len() > 0;
            }
            WaypointCheck::Arrived => true,
            WaypointCheck::Last => return len() == 1 && is_path_done(unit),
        };
        if !flag {
            return false;
        }
        UnitStep::live(unit, |mut step| {
            step.edit_path(PathEdit::ClearCollision { require_arrival: check == WaypointCheck::Arrived })
        })
    }

    /// `FindWaypointAtTile(x, y)`: the first waypoint on the tile (an off-map one at its closest tile).
    pub fn at_tile(unit: u64, x: i64, y: i64) -> Option<usize> {
        let points = with_list(unit, |l| l.locations())?;
        let mut i = 0;
        while i < points.len() {
            if crate::units::rec::MapSource::Active(0)
                .read(|_, map| scan_tiles(&points, &mut i, (x, y), |tx, ty| map.tile(tx, ty).is_some()))
                .unwrap_or(false)
            {
                return Some(i);
            }
            let point = *points.get(i)?;
            let (_, qx, qy) = crate::terrain::ground::closest_tile(point);
            if (i64::from(qx), i64::from(qy)) == (x, y) {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    /// The landing aircraft's path check: a next waypoint it cannot reach (unless
    /// an empty paratrooper bomber's) is replaced by its landing point.
    pub fn fly_check_path(unit: u64) {
        let Some((next, _)) = with_list(unit, |l| l.path_start()).flatten() else { return };
        let Some(ok) = RecordRead::scope(|t| {
            let u = unit_view(t, unit)?;
            let bomber = u.class().is_some_and(|c| c.unit_class().fields.mIsParatrooperBomber);
            Some(!bomber || u.cargo_len() != 0)
        }) else {
            return;
        };
        if ok && !crate::units::uu_host::can_get_to(unit, next[0] as i32, next[1] as i32) {
            drop_path_safe(unit);
            let mut target = next;
            // SAFETY: a live unit, three floats
            crate::units::landing::ee_units_find_landing_point(unit, &mut target);
            add(unit, target, false);
        }
    }

    struct AutoWaypoint {
        unit: u64,
        source: WaypointSource,
        at: [f32; 3],
    }

    impl GoalMutation for AutoWaypoint {
        type Pending = u64;
        fn prepare_in(self, world: &mut crate::World, registered: bool) -> u64 {
            let (arg, forced_move) = waypoint_flags(world, self.unit, self.source);
            let record = crate::units::location::EeUnitsLocationGoal {
                location: self.at,
                forced_move,
                auto_waypoint: true,
                ..Default::default()
            };
            goal_obj::GoalSeed::Location(record).insert_in(world, arg, registered).expect("waypoints need no target")
        }
    }

    /// `EEUGRust::NewLocation(at, arg, forced, false, 0, true, 0)`: an auto-waypoint location goal.
    pub(crate) fn new_auto_waypoint(unit: u64, source: WaypointSource, at: [f32; 3]) -> u64 {
        AutoWaypoint { unit, source, at }.commit().1
    }

    fn finish(unit: u64) {
        crate::units::goals::refresh_both(unit);
    }

    /// `SetGroupPathGoals(path)`: a group path given to the unit as auto-waypoint location goals (replacing its
    /// location goal, or after its pending attack), its first points near its start sector skipped, the unit set
    /// moving.
    pub fn group_path_goals(unit: u64, path: &[[f32; 3]]) {
        let request = GroupPath { map: crate::astar::world_view::cm(), path };
        let Some(route) = request.commit(unit) else { return finish(unit) };
        let replaced = !route.keep_attack && !route.points.is_empty();
        for p in route.points.iter().rev() {
            let g = new_auto_waypoint(unit, WaypointSource::Group(route.original), *p);
            if route.keep_attack {
                crate::units::goals::add_goal(unit, 0, 1, g);
            } else {
                crate::units::goals::ee_units_unit_set_goal(unit, g, true, 0);
            }
        }
        if (ResumeRoute { replaced }).commit(unit) {
            prepare_to_move(unit);
            finish(unit);
        }
    }

    /// External callers only inspect the deque. The mutable path lives in the unit.
    pub(crate) fn with_list<R>(unit: u64, f: impl FnOnce(&EeUnitsWaypoints) -> R) -> Option<R> {
        rec::with_unit(unit, |u| u.waypoints.as_deref().map(f)).flatten()
    }

    /// `AddWaypoint(at, snap)`: off-map points are refused unless snapped (the snap's closest tile is not read).
    pub fn add(unit: u64, at: [f32; 3], snap: bool) {
        UnitStep::live(unit, |mut step| step.edit_path(PathEdit::Add { at, snap }));
    }

    /// Remove the front waypoint if present. An empty path still resets collision recovery.
    pub fn advance_waypoint(unit: u64) -> bool {
        UnitStep::live(unit, |mut step| step.edit_path(PathEdit::Remove(PathRemoval::Next)))
    }

    pub(crate) fn drop_path_safe(unit: u64) {
        UnitStep::live(unit, |mut step| step.drop_path());
    }

    /// `DropPath()`
    pub fn drop_path(unit: u64) {
        drop_path_safe(unit);
    }

    #[derive(Clone, Copy)]
    struct StartSnap {
        taken: bool,
    }

    impl RecordQuery for StartSnap {
        type Value = Snap;
        fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
            Snap::prepare(world, unit, self.taken)
        }
    }

    /// Resolving the location can replace the path and the current goal.
    /// If no snap is needed, the first read can prepare PathTaken itself.
    pub fn snap_and_take(unit: u64, taken: bool) {
        let after = match (StartSnap { taken }).live(unit) {
            Snap::Ready(call) => call,
            Snap::Location(call) => {
                let at = call.location();
                UnitStep::live(unit, |step| step.finish_snap(at, taken))
            }
        };
        if let Some(call) = after {
            call.invoke((unit, 0));
        }
    }

    /// `EEUnitClass::AdjustPath(unit, path, smooth)`: the naval classes' bodies (ee_sim::units cls_dispatch.rs).
    pub fn adjust_path(unit: u64, path: &mut Vec<[f32; 3]>, smooth: bool) {
        let Some((kinds, sphere, class)) = RecordRead::scope(|t| {
            let u = unit_view(t, unit)?;
            let c = u.class()?;
            Some((class_kinds_of(c.category() as u32), c.unit_class().fields.mInnerCollisionSphere, c.handle()))
        }) else {
            return;
        };
        if kinds & EE_CLASS_KIND_SEA_ANIMAL != 0 {
            crate::units::ucg_sea::sea_animal_path(class, unit, path);
        } else if kinds & (EE_CLASS_KIND_NAVAL_TRANSPORT | EE_CLASS_KIND_NAVAL) != 0 {
            let kept = crate::units::uu_ffi::naval_path(unit, path, smooth);
            if smooth {
                *path = kept.iter().map(|&i| path[i as usize]).collect();
            }
        } else if smooth
            && kinds & (EE_CLASS_KIND_NAVAL_CITIZEN | EE_CLASS_KIND_NAVAL_PRIEST | EE_CLASS_KIND_SUBMERGED_NAVAL) != 0
        {
            let mut step = um::lrintf(sphere);
            if (kinds & EE_CLASS_KIND_NAVAL_CITIZEN != 0 && step < 0) || step == 0 {
                step = 1;
            }
            *path = thin_path(path, step);
        }
    }

    /// `TakePath(path, smooth)`: the class's `AdjustPath`, then the points as waypoints, last first, skipping the
    /// start (and the unit's own tile).
    pub fn take_path(unit: u64, path: &mut Vec<[f32; 3]>, smooth: bool) {
        let tile = RecordRead::scope(|t| unit_view(t, unit).map_or((0, 0), |u| u.tile_xy()));
        let skip = take_path_skip(tile, path);
        adjust_path(unit, path, smooth);
        let end = path.len().saturating_sub(skip - 1);
        if end > 0 {
            UnitStep::live(unit, |mut step| step.edit_path(PathEdit::AppendReversed(&path[..end])));
        }
    }
}

// ---- the complex unit's path members by unit address (EEComplexUnit's inline members)

/// `DropPath()` of the complex unit `unit`.
#[cfg(not(test))]
pub fn ee_units_waypoints_drop(unit: u64) {
    drop_path_safe(unit)
}

/// `SetGroupPathGoals(path)` of complex unit `unit`.
#[cfg(not(test))]
pub fn ee_units_waypoints_group_path_goals(unit: u64, path: &[[f32; 3]]) {
    group_path_goals(unit, path);
}

/// `FindWaypointAtTile(x, y)` of complex unit `unit`: the waypoint, if one is on the tile.
#[cfg(not(test))]
pub fn waypoint_at_tile(unit: u64, x: i32, y: i32) -> Option<EeUnitsWaypoint> {
    let i = at_tile(unit, x as i64, y as i64)?;
    with_list(unit, |l| l.get(i).copied()).flatten()
}

/// Safe read-only lookup of a complex unit's waypoint at tile `(x, y)` inside an already-held `&World`.
pub fn waypoint_at_tile_in(world: &crate::World, unit: crate::ids::UnitId, x: i32, y: i32) -> Option<EeUnitsWaypoint> {
    let list = world.units().get(unit)?.waypoints.as_deref()?;
    let map = world.map()?;
    list.list.iter().copied().find(|waypoint| {
        let [px, py, pz] = waypoint.location;
        let tile = (um::floor(px), um::floor(py));
        let at = if map.tile(i64::from(tile.0), i64::from(tile.1)).is_some() {
            tile
        } else {
            map.terrain.closest_tile_to_point(ee_base::math::types::Ge3DPoint::new(px, py, pz))
        };
        at == (x, y)
    })
}

#[cfg(test)]
#[path = "waypoints_tests.rs"]
mod tests;
