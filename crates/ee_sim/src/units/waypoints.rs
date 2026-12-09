//! A complex unit's path (`EEComplexUnit::mWaypoints`, the paths lane's round 1): the waypoint deque is a Rust
//! object ([`EeUnitsWaypoints`]) the C++ member (`EEWaypointList`, ee/EEUnit.h) owns by its handle, and the bodies
//! over it are here: `AddWaypoint`, `NextWaypoint`, `DropPath`, `GetPathStart`, `GetPathLength`,
//! `GetNextWaypointPoint`, `GetSecondWaypoint`, `SnapLastWaypoint`, `TakePath` with the classes' `AdjustPath` and
//! `EEPathManager::MergeWaypoints`. Rust reaches a unit's list through `Unit::waypoints`.
//! member's first word is the handle).
//!
//! The elements' layout is `EEComplexUnitWaypoint`'s (a `GE3DPoint`, the running distance, the distance at its
//! start): C++ reads them in place (`EEWaypointList::operator[]`, valid until the list changes).

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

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

/// `GetPathStart`'s and the others' "no path" answer.
pub const EE_UNITS_WAYPOINTS_NONE: i32 = 7;

// ---- the path bodies' C++ calls (EEComplexUnit.cpp: statements of `ee_units_cu_host` since units round 14, one
// each; `unit` the unit, `arg` (the host's `a`) a goal or a value)
/// `SetGoal(arg, 1, 0)`, `mGoalQueues[0].Insert(1, arg)`, `RefreshGoals()`, `RefreshActiveGoal()`
pub const EE_UNITS_WP_SET_GOAL: i32 = 15000;
pub const EE_UNITS_WP_INSERT_GOAL: i32 = 15001;
pub const EE_UNITS_WP_REFRESH_GOALS: i32 = 15002;
pub const EE_UNITS_WP_REFRESH_ACTIVE_GOAL: i32 = 15003;
/// `StartAction(arg)`, the class's `ActionChanged(unit)`
pub const EE_UNITS_WP_START_ACTION: i32 = 15004;
pub const EE_UNITS_WP_ACTION_CHANGED: i32 = 15005;
/// the first goal queue's length and last goal
pub const EE_UNITS_WP_QUEUE_LENGTH: i32 = 15006;
pub const EE_UNITS_WP_QUEUE_BACK: i32 = 15007;
/// the player's `IsHuman()`; `mBoundedPathTiles.clear()`; `gEEAIRegionSize`
pub const EE_UNITS_WP_IS_HUMAN: i32 = 15008;
pub const EE_UNITS_WP_CLEAR_BOUNDED: i32 = 15009;
// (10 was RefreshPath: refresh_path)
pub const EE_UNITS_WP_REGION_SIZE: i32 = 15011;
/// `EELocationGoalPoint(arg)` into the point; the world map's closest tile to the point (x | y << 32)
pub const EE_UNITS_WP_GOAL_POINT: i32 = 15012;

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

#[cfg(not(test))]
pub use game::*;

#[cfg(not(test))]
mod game {
    use super::*;
    use crate::astar::pm::{self, PathCall};
    use crate::units::cls_dispatch::{EE_UNITS_BODY_ADJUST_PATH, EE_UNIT_CLASS_BODIES};
    use crate::units::goal_obj;
    use crate::units::rec::{unit_view, with_unit_mut};
    use crate::units::rust_goal::{EeUnitsGoalIo, EE_UNITS_GOAL_LOCATION, EE_UNITS_GOAL_PATH_TAKEN};
    use crate::world::{UnitView, WorldRead, WorldView};

    #[inline]
    fn ptr_mut<T>(h: u64) -> *mut T {
        std::ptr::with_exposed_provenance_mut(h as usize)
    }

    /// the path bodies' C++ calls (`EE_UNITS_WP_*`: statements of the unit host, EEComplexUnit.cpp)
    fn ee_units_wp_host(op: i32, unit: u64, arg: u64, point: Option<&mut [f32; 3]>) -> i64 {
        let mut f = [0.0f32; 4];
        if let Some(p) = point.as_deref() {
            f[..3].copy_from_slice(p);
        }
        // SAFETY: the statement on the objects its body passed (unverified: census-laundering.md)
        let r = if let Some(v) = unsafe { crate::units::host_fwd::cu(op, unit, arg, 0, 0, &mut f) } {
            v
        } else {
            (crate::host::game().ee_units_cu_host)(op, unit, arg, 0, 0, Some(&mut f))
        };
        if let Some(p) = point {
            p.copy_from_slice(&f[..3]);
        }
        r
    }

    fn read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
        crate::units::uu_host::read(f)
    }

    /// One of the path bodies' C++ calls (`EE_UNITS_WP_*`).
    pub fn host(op: i32, unit: u64, arg: u64) -> i64 {
        if let Some(v) = crate::units::cu_view::wp_view(op, unit) {
            return v;
        }
        match op {
            EE_UNITS_WP_START_ACTION => {
                crate::units::uai_fwd_view::start_action(unit, arg as u32 as i32 as i64);
                return 0;
            }
            EE_UNITS_WP_ACTION_CHANGED => {
                let class = crate::units::rec::unit_class_handle(unit);
                crate::units::uck_kinds::game::call(
                    crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED,
                    [class, unit, 0],
                    [0, 0],
                    0.0,
                );
                return 0;
            }
            // units round 20 (fork C): `GetPlayer()->IsHuman()` (the player's kind tag)
            EE_UNITS_WP_IS_HUMAN => {
                return crate::units::cu_fwd_view::human(crate::units::cu_fwd_view::owner(unit));
            }
            _ => {}
        }
        ee_units_wp_host(op, unit, arg, None)
    }

    /// `EEComplexUnit::RefreshPath`: the unit's pending group path completed (`CompleteAutoPath` of its active
    /// group's request for it, while not done) and, with at most two waypoints left, its own (`CompletePath`).
    pub fn refresh_path(unit: u64) {
        let (group, id) = read(|t| unit_view(t, unit).map_or((0, 0), |u| (u.active_group_handle(), u.id())));
        if group != 0 {
            // the group's GetUnitPath (group_obj.rs)
            let path = crate::units::group_host::ee_units_group_get(ptr_mut(group), 6, i64::from(id)) as u64;
            let pending = (path != 0 && crate::astar::request::with_request(path, |q| !q.r.done).unwrap_or(false))
                .then_some(path);
            if let Some(path) = pending {
                pm::call(PathCall::CompleteAutoPath { request: path });
            }
        }
        if with_list(unit, |l| l.len()).unwrap_or(0) <= 2 {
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

    /// The path sector at a tile (`GetPathSector`: 0 off the map) and its centre.
    fn sector_at(x: i64, y: i64) -> u64 {
        let Some(r) = crate::astar::world_view::cm() else { return 0 };
        match r.sector_index(x as i32, y as i32) {
            Some(i) => {
                r.tables().tables[crate::astar::cm::EeAStarCmTable::PathSectors as usize].get(i).copied().unwrap_or(0)
            }
            None => 0,
        }
    }
    fn sector_center(h: u64) -> (i64, i64) {
        crate::astar::objects::with_sector(h, |s| (s.center.x as i64, s.center.y as i64)).unwrap_or((0, 0))
    }
    fn distance_squared(a: (i64, i64), b: (i64, i64)) -> i64 {
        let (dx, dy) = ((a.0 - b.0) as i32, (a.1 - b.1) as i32);
        i64::from(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)))
    }

    /// `ShouldMoveToNextAutoWaypoint()`.
    ///
    /// # Safety
    /// `unit` a live complex unit.
    pub fn next_auto(unit: u64) -> bool {
        let (goal, location) = read(|t| {
            let Some(u) = unit_view(t, unit) else { return (0, false) };
            (u.goal_handle(), u.goal().is_some_and(|(k, _)| k == crate::units::location::GOAL_LOCATION))
        });
        if !location
            || !crate::units::location::get(goal).auto_waypoint
            || host(EE_UNITS_WP_QUEUE_LENGTH, unit, 0) <= 1
            || !is_path_done(unit)
            || has_auto_path(unit)
        {
            return false;
        }
        let region_size = host(EE_UNITS_WP_REGION_SIZE, unit, 0) as i32;
        let Some((n, back)) = with_list(unit, |l| (l.len() as i32, l.back().map(|w| w.location))) else {
            return false;
        };
        let result = n <= region_size;
        if result || n <= 0 {
            return result;
        }
        let back = back.expect("a waypoint");
        read(|t| {
            let Some(u) = unit_view(t, unit) else { return false };
            let (tx, ty) = u.tile_xy();
            let from = sector_at(tx, ty);
            if from == 0 {
                return false;
            }
            let to = sector_at(i64::from(um::floor(back[0])), i64::from(um::floor(back[1])));
            if to == 0 {
                return false;
            }
            let sea = u.class().is_some_and(|c| c.unit_class().fields.mDomains & MOVEMENT_SEA != 0);
            let rank = u.complex_fields().mFormationRank as i32;
            let limit = auto_waypoint_limit(sea, region_size, rank);
            n <= limit && distance_squared(sector_center(from), sector_center(to)) < 2
        })
    }

    /// The trigger host's waypoint step (`EE_UNITS_COND_WAYPOINT_STEP`, `c`): no more waypoints (0), the next one
    /// retrieved (1), arrived (2), one left with the path done (3).
    ///
    /// # Safety
    /// `unit` a live complex unit.
    pub fn waypoint_step(unit: u64, c: i64) -> i64 {
        let len = || with_list(unit, |l| l.len()).unwrap_or(0);
        let flag = match c {
            0 => {
                let mut f = len() == 0;
                if f && (!has_auto_path(unit) || !is_path_done(unit)) {
                    refresh_path(unit);
                    f = len() == 0;
                }
                f
            }
            1 => {
                if len() == 0 {
                    refresh_path(unit);
                    return i64::from(len() > 0);
                }
                if len() == 1 {
                    refresh_path(unit);
                }
                return 1;
            }
            2 => read(|t| unit_view(t, unit).is_some_and(|u| u.complex_fields().mHasArrived)),
            _ => return i64::from(len() == 1 && is_path_done(unit)),
        };
        if flag {
            with_unit_mut(unit, |u| {
                if u.complex.mCollisionState != 0 {
                    u.complex.mCollisionState = 0;
                }
            });
        }
        i64::from(flag)
    }

    /// `FindWaypointAtTile(x, y)`: the first waypoint on the tile (an off-map one at its closest tile).
    pub fn at_tile(unit: u64, x: i64, y: i64) -> Option<usize> {
        let points = with_list(unit, |l| l.locations())?;
        for (i, p) in points.iter().enumerate() {
            let (mut wx, mut wy) = (i64::from(um::floor(p[0])), i64::from(um::floor(p[1])));
            let on = read(|t| WorldView::global(t).and_then(|w| w.map()).is_some_and(|m| m.tile(wx, wy).is_some()));
            if !on {
                let (_, qx, qy) = (crate::host::game().ee_units_map_closest_tile)(0, [p[0], p[1], p[2]]);
                wx = i64::from(qx);
                wy = i64::from(qy);
            }
            if wx == x && wy == y {
                return Some(i);
            }
        }
        None
    }

    /// The landing aircraft's path check (`EE_UNITS_ACT_FLY_CHECK_PATH`): a next waypoint it cannot reach (unless
    /// an empty paratrooper bomber's) is replaced by its landing point.
    pub fn fly_check_path(unit: u64) {
        let Some((next, _)) = with_list(unit, |l| l.path_start()).flatten() else { return };
        let Some(ok) = read(|t| {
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
            add_safe(unit, target, false);
        }
    }

    fn goal_call(stmt: i32, goal: u64, unit: u64, io: Option<&mut EeUnitsGoalIo>) {
        match io {
            Some(io) => {
                goal_obj::invoke_io(goal, stmt, (unit, 0), io);
            }
            None => {
                goal_obj::invoke(goal, stmt, (unit, 0));
            }
        }
    }

    /// `EEUGRust::NewLocation(at, arg, forced, false, 0, true, 0)`: an auto-waypoint location goal.
    pub fn new_auto_waypoint(at: [f32; 3], arg: bool, forced: bool) -> u64 {
        let goal = goal_obj::goal_new(crate::units::location::GOAL_LOCATION, arg);
        let mut io = EeUnitsGoalIo::default();
        io.i[0] = i64::from(forced);
        io.i[2] = 1;
        io.f[..3].copy_from_slice(&at);
        goal_call(crate::units::rust_goal::EE_UNITS_GOAL_NEW_LOCATION, goal, 0, Some(&mut io));
        goal
    }

    fn set_group_path_state(goal: u64, state: u8) {
        let mut r = crate::units::location::get(goal);
        r.group_path_state = state;
        crate::units::location::put(goal, r);
    }

    fn goal_kind(g: u64) -> u8 {
        if g == 0 {
            0
        } else {
            goal_obj::goal_kind_at(g as usize)
        }
    }

    fn goal_of(unit: u64) -> u64 {
        read(|t| unit_view(t, unit).map_or(0, |u| u.goal_handle()))
    }

    fn finish(unit: u64) {
        host(EE_UNITS_WP_REFRESH_GOALS, unit, 0);
        host(EE_UNITS_WP_REFRESH_ACTIVE_GOAL, unit, 0);
    }

    /// `SetGroupPathGoals(path)`: a group path given to the unit as auto-waypoint location goals (replacing its
    /// location goal, or after its pending attack), its first points near its start sector skipped, the unit set
    /// moving.
    pub fn group_path_goals(unit: u64, path: &[[f32; 3]]) {
        use crate::units::location::GOAL_LOCATION;
        let goal = goal_of(unit);
        let kind = goal_kind(goal);
        let attack = kind == 2;
        let has_location = kind == GOAL_LOCATION || kind == GOAL_HEAL_UNIT;
        let location = kind == GOAL_LOCATION;
        let (alive, start, command) = read(|t| {
            let u = unit_view(t, unit).expect("a live unit");
            let (tx, ty) = u.tile_xy();
            let alive = u.hit_points() >= 1 && !u.complex_fields().mIsDisabled && u.tile().is_some();
            (alive, sector_at(tx, ty), u.command_type())
        });
        let mut keep_attack = false;
        let mut replaced = false;
        if !alive {
            return finish(unit);
        }
        if !has_location {
            if !attack {
                if command != crate::units::location::ACTION_IDLE as u32 {
                    return finish(unit);
                }
            } else if !goal_obj::goal_b1c(goal) {
                keep_attack = true;
                if host(EE_UNITS_WP_QUEUE_LENGTH, unit, 0) < 2 {
                    return finish(unit);
                }
            }
        } else if location {
            set_group_path_state(goal, 3);
        }
        if !keep_attack {
            if host(EE_UNITS_WP_QUEUE_LENGTH, unit, 0) == 0 {
                return finish(unit);
            }
            let back = host(EE_UNITS_WP_QUEUE_BACK, unit, 0) as u64;
            if goal_kind(back) == GOAL_LOCATION && crate::units::location::get(back).auto_waypoint {
                return finish(unit);
            }
        }
        if path.len() >= 2 {
            let kept = skip_near_start(path, &mut |i| {
                let s = sector_at(i64::from(um::floor(path[i][0])), i64::from(um::floor(path[i][1])));
                distance_squared(sector_center(start), sector_center(s)) < 2
            });
            for p in kept.iter().rev() {
                let current = goal_of(unit);
                let arg = current != 0 && goal_obj::goal_b1c(current);
                let forced = location && crate::units::location::get(goal).forced_move;
                let g = new_auto_waypoint(*p, arg, forced);
                if !keep_attack {
                    host(EE_UNITS_WP_SET_GOAL, unit, g);
                    replaced = true;
                } else {
                    host(EE_UNITS_WP_INSERT_GOAL, unit, g);
                }
            }
        }
        host(EE_UNITS_WP_REFRESH_GOALS, unit, 0);
        host(EE_UNITS_WP_REFRESH_ACTIVE_GOAL, unit, 0);
        if !replaced {
            let current = goal_of(unit);
            let k = goal_kind(current);
            if !(k == GOAL_LOCATION || k == GOAL_HEAL_UNIT) {
                return finish(unit);
            }
            let mut at = [0.0f32; 3];
            ee_units_wp_host(EE_UNITS_WP_GOAL_POINT, unit, current, Some(&mut at));
            let (x, y) = (i64::from(um::floor(at[0])), i64::from(um::floor(at[1])));
            let tile = read(|t| unit_view(t, unit).map_or((0, 0), |u| u.tile_xy()));
            if tile == (x, y) {
                return finish(unit);
            }
            if let Some(b) = with_list(unit, |l| l.back().copied()).flatten() {
                if i64::from(um::floor(b.location[0])) == x && i64::from(um::floor(b.location[1])) == y {
                    return finish(unit);
                }
            }
            if k == GOAL_LOCATION {
                set_group_path_state(current, 4);
            }
        }
        host(EE_UNITS_WP_START_ACTION, unit, crate::units::location::ACTION_PREPARE_TO_MOVE as u64);
        host(EE_UNITS_WP_ACTION_CHANGED, unit, 0);
        finish(unit);
    }

    /// Runs `f` on `unit`'s waypoint deque (reads the owned `Box<EeUnitsWaypoints>` from `Units`).
    pub(crate) fn with_list<R>(unit: u64, f: impl FnOnce(&mut EeUnitsWaypoints) -> R) -> Option<R> {
        with_unit_mut(unit, |u| u.waypoints.as_deref_mut().map(f)).flatten()
    }

    /// The unit's list (`unit` a live `EEComplexUnit*`).
    ///
    /// # Safety
    /// `unit` is a live complex unit; the list is not used across a call that could delete the unit.
    pub unsafe fn list<'a>(unit: u64) -> &'a mut EeUnitsWaypoints {
        let ptr = with_unit_mut(unit, |u| u.waypoints_mut_ptr()).expect("live complex unit waypoints");
        // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
        unsafe { crate::world::unit_arrays::mut_at(ptr as usize) }
    }

    fn reset_collision_count(u: &UnitView<'_>) {
        with_unit_mut(u.handle(), |unit| {
            unit.complex.mCollisionResolutionCount = 0.0;
        });
    }

    fn add_safe(unit: u64, at: [f32; 3], snap: bool) {
        let Some(from) = read(|t| {
            let u = unit_view(t, unit)?;
            if !snap {
                if let Some(m) = WorldView::global(t).and_then(|w| w.map()) {
                    let (x, y) = (um::floor(at[0]) as i32, um::floor(at[1]) as i32);
                    let f = &m.as_map().rts;
                    let (a, b, c) = (f.mL195608, f.mL19560C, f.mL195610);
                    if x + y == a || y - x == c || x + y == b || x - y == c {
                        return None;
                    }
                }
            }
            Some(u.location())
        }) else {
            return;
        };
        with_list(unit, |l| l.add(at, from));
    }

    /// `AddWaypoint(at, snap)`: off-map points are refused unless snapped (the snap's closest tile is not read).
    ///
    /// # Safety
    /// `unit` is a live complex unit.
    pub fn add(unit: u64, at: [f32; 3], snap: bool) {
        add_safe(unit, at, snap);
    }

    pub(crate) fn next_safe(unit: u64) -> i32 {
        let r = if with_list(unit, |l| l.pop_front().is_some()).unwrap_or(false) { 0 } else { EE_UNITS_WAYPOINTS_NONE };
        read(|t| {
            if let Some(u) = unit_view(t, unit) {
                reset_collision_count(&u);
            }
        });
        r
    }

    /// `NextWaypoint()`: the first dropped (7: none); the collision count reset either way.
    ///
    /// # Safety
    /// `unit` is a live complex unit.
    pub fn next(unit: u64) -> i32 {
        next_safe(unit)
    }

    pub(crate) fn drop_path_safe(unit: u64) {
        with_list(unit, |l| l.clear());
        read(|t| {
            if let Some(u) = unit_view(t, unit) {
                reset_collision_count(&u);
            }
        });
    }

    /// `DropPath()`
    ///
    /// # Safety
    /// `unit` is a live complex unit.
    pub fn drop_path(unit: u64) {
        drop_path_safe(unit);
    }

    /// `SnapLastWaypoint()`: the last waypoint re-added at the goal's location when both share a tile.
    pub fn snap_last(unit: u64) {
        let Some((goal, kind)) = read(|t| {
            let u = unit_view(t, unit)?;
            let goal = u.goal_handle();
            if goal == 0 {
                return None;
            }
            let (kind, _) = u.goal()?;
            Some((goal, kind))
        }) else {
            return;
        };
        if with_list(unit, |l| l.is_empty()).unwrap_or(true) || !snaps_to_goal(kind) {
            return;
        }
        let mut io = EeUnitsGoalIo::default();
        goal_call(EE_UNITS_GOAL_LOCATION, goal, 0, Some(&mut io));
        let at = [io.f[0], io.f[1], io.f[2]];
        let Some(last) = with_list(unit, |l| l.back().copied()).flatten() else { return };
        if um::floor(last.location[0]) == um::floor(at[0]) && um::floor(last.location[1]) == um::floor(at[1]) {
            with_list(unit, |l| l.pop_back());
            add_safe(unit, at, false);
        }
    }

    /// The path manager's `EE_PATH_UNIT_SNAP`: the snap, then the goal's `PathTaken(unit)` when `taken`.
    ///
    /// # Safety
    /// `unit` is a live complex unit.
    pub fn snap_and_take(unit: u64, taken: bool) {
        snap_last(unit);
        if taken {
            let goal = read(|t| unit_view(t, unit).map_or(0, |u| u.goal_handle()));
            if goal != 0 {
                goal_call(EE_UNITS_GOAL_PATH_TAKEN, goal, unit, None);
            }
        }
    }

    /// `EEUnitClass::AdjustPath(unit, path, smooth)`: the naval classes' bodies (ee_sim::units cls_dispatch.rs).
    pub fn adjust_path(unit: u64, path: &mut Vec<[f32; 3]>, smooth: bool) {
        let Some((body, sphere, class)) = read(|t| {
            let u = unit_view(t, unit)?;
            let c = u.class()?;
            let category = c.category();
            let body =
                if category < 256 { EE_UNIT_CLASS_BODIES[EE_UNITS_BODY_ADJUST_PATH][category as usize] } else { 0 };
            Some((body, c.unit_class().fields.mInnerCollisionSphere, c.handle()))
        }) else {
            return;
        };
        match body {
            // the naval citizen's (a step under 1 is 1), the priest ship's (a step of 0 is 1)
            1 | 2 | 5 => {
                if !smooth {
                    return;
                }
                let mut step = um::lrintf(sphere);
                if (body == 1 && step <= 0) || step == 0 {
                    step = 1;
                }
                *path = thin_path(path, step);
            }
            3 => {
                // EEAdjustNavalPath (its UUNT note)
                let kept = crate::units::uu_ffi::naval_path(unit, path, smooth);
                if smooth {
                    *path = kept.iter().map(|&i| path[i as usize]).collect();
                }
            }
            4 => crate::units::ucg_sea::sea_animal_path(class, unit, path),
            _ => {}
        }
    }

    /// `TakePath(path, smooth)`: the class's `AdjustPath`, then the points as waypoints, last first, skipping the
    /// start (and the unit's own tile).
    pub fn take_path(unit: u64, path: &mut Vec<[f32; 3]>, smooth: bool) {
        let tile = read(|t| unit_view(t, unit).map_or((0, 0), |u| u.tile_xy()));
        let skip = take_path_skip(tile, path);
        adjust_path(unit, path, smooth);
        let mut i = path.len() as i64 - skip as i64;
        while i >= 0 {
            add_safe(unit, path[i as usize], false);
            i -= 1;
        }
    }
}

// ---- the complex unit's path members by unit address (EEComplexUnit's inline members)

/// `NextWaypoint()` of the complex unit `unit`: 0, or 7 without one.
///
/// # Safety
/// `unit` is a live complex unit.
#[cfg(not(test))]
pub fn ee_units_waypoints_next(unit: u64) -> i32 {
    next_safe(unit)
}

/// `DropPath()` of the complex unit `unit`.
///
/// # Safety
/// `unit` is a live complex unit.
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
///
/// # Safety
/// `unit` is a live complex unit.
#[cfg(not(test))]
pub fn waypoint_at_tile(unit: u64, x: i32, y: i32) -> Option<EeUnitsWaypoint> {
    let i = at_tile(unit, x as i64, y as i64)?;
    with_list(unit, |l| l.get(i).copied()).flatten()
}

/// Safe read-only lookup of a complex unit's waypoint at tile `(x, y)` inside an already-held `&World`.
pub fn waypoint_at_tile_in(world: &crate::World, unit: crate::ids::UnitId, x: i32, y: i32) -> Option<EeUnitsWaypoint> {
    let list = world.units().get(unit)?.waypoints.as_deref()?;
    let points = list.locations();
    let (tx, ty) = (i64::from(x), i64::from(y));
    let mut found = None;
    for (i, p) in points.iter().enumerate() {
        let (mut wx, mut wy) = (i64::from(ee_base::math::um::floor(p[0])), i64::from(ee_base::math::um::floor(p[1])));
        let on = world.map().is_some_and(|m| m.tile(wx, wy).is_some());
        if !on {
            let (_, qx, qy) = (crate::host::game().ee_units_map_closest_tile)(0, [p[0], p[1], p[2]]);
            wx = i64::from(qx);
            wy = i64::from(qy);
        }
        if wx == tx && wy == ty {
            found = Some(i);
            break;
        }
    }
    list.get(found?).copied()
}

#[cfg(test)]
#[path = "waypoints_tests.rs"]
mod tests;
