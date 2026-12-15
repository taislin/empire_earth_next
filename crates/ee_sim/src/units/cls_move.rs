//! The movement bodies of `EEUnitClass` (the unit classes cluster, round 1; EEUnitClass.cpp until this round):
//! `FindPath` (the melee sidestep, the bounded path toward the next waypoints), the class's `NextWaypoint` (the
//! blocked-tile and cut-corner tests), `PathToGoal`, `PathToward`, `AddWaypointAt`, `BaseHasArrived`, `Flee` and
//! `FleeAttacker`. The C++ members are one-line calls of the entry points in cls_move_host.rs.
//!
//! The world is the [`MoveHost`]: the unit's and class's plain members are read (and the plain stores the C++ made
//! on them written) in place on the records their objects derive from ([`EeUnitsUuUnit`]), never across a host call;
//! the unit utilities the C++ called (`EECanStandOn`, `EEIsTileTopAbove`, `EEGetUnitTiles`, `EEGetTileLine`,
//! `EEMoveInDirection`, `EETurnAway`) are the same Rust entry points with their UUTL notes; everything else (the
//! goals, the waypoints, the path manager, the random draws, the actions) is a host question or statement, asked in
//! the C++'s order.
//!
//! Determinism (RUST_PLAN 2.1): the C++'s float operations in order, `long` as `i32`, `UMFloor` and
//! `UMFloorUnsigned` as ee_base's, `UMFloatToLong` as `lrintf`.

// The C++'s negated float comparisons (`!(a < b)`) are kept as written: they differ from the flipped comparison for
// a NaN.
// `c_long` is 32 bits on Windows and 64 on LP64: the casts are needed there.
#![allow(clippy::neg_cmp_op_on_partial_ord, clippy::unnecessary_cast)]

use crate::combat::goal_attack::Sidestep;
use crate::units::unit_class_fields::EeUnitsUnitClassFields;
use crate::units::unit_fields::{EeUnitsComplexUnitFields, EeUnitsUnitFields};
use crate::units::uu::EeUnitsUuUnit;
use crate::units::uu_tiles::Tile;
use ee_base::math::types::{Ge3DPoint, GeTransformation, GeVector};
use ee_base::math::um::{floor, floor_unsigned, lrintf, um_arctan2};

/// The C++ enums the bodies test.
/// cbindgen:ignore
pub mod k {
    pub const MV_MOVEMENT_AIR: u8 = 1;
    pub const MV_MOVEMENT_LAND: u8 = 2;
    pub const MV_MOVEMENT_SEA: u8 = 4;
    pub const MV_MOVEMENT_SPACE: u8 = 8;
    pub const MV_GOAL_LOCATION: i32 = 1;
    pub const MV_GOAL_ATTACK_UNIT: i32 = 2;
    pub const MV_GOAL_EXPLORE: i32 = 10;
    pub const MV_ACTION_FIND_NEW_RESOURCE: i32 = 4006;
    pub const MV_ACTION_IDLE: i32 = 5000;
    pub const MV_ACTION_PREPARE_TO_MOVE: i32 = 8000;
    /// `kHeadingUnset`
    pub const MV_HEADING_UNSET: f32 = -10000.0;
    /// `kMinWaypointDistanceSquared`
    pub const MV_MIN_WAYPOINT_DISTANCE_SQUARED: f32 = 36.0;
    /// `kFleeDistanceScale`
    pub const MV_FLEE_DISTANCE_SCALE: f32 = 1.5;
    /// `k447AF0` (the near point of `PathToward`)
    pub const MV_NEAR: f32 = 0.01;
    /// the squeezed side's count
    pub const MV_SQUEEZED: i32 = 0x7fff_ffff;
}
use k::*;

/// The speed and turn rate must come from the same movement group.
#[derive(Debug, PartialEq)]
pub struct PathStride {
    step: f32,
    height: f32,
}

impl PathStride {
    pub(super) fn new(linear: f32, angular: f32, height: f32) -> Self {
        Self { step: linear * 2.0 / angular, height }
    }
}

/// Motion records for one generation. Test the current tile and collision
/// state before updating them, without retaining any fields over a callback.
pub struct Motion<'a> {
    pub tile: Tile,
    pub record: &'a EeUnitsUnitFields,
    pub cx: &'a mut EeUnitsComplexUnitFields,
}

impl Motion<'_> {
    fn arrive(self, destination: Tile) -> bool {
        if self.tile != destination {
            return false;
        }
        self.cx.mHasArrived = true;
        self.cx.mCollisionResolutionCount = 0.0;
        true
    }

    pub(super) fn stop_for_collision(self) {
        self.cx.mCollisionResolutionCount = 0.;
        crate::units::cu_inline::ee_units_cu_set_velocity(self.record, self.cx, 0.);
        if self.cx.mCurrentPhysicsAction != 6 {
            self.cx.mCurrentPhysicsAction = 6;
        }
    }

    fn repeated_collision(self) -> bool {
        if self.cx.mCollisionState == 2 {
            return true;
        }
        self.cx.mCollisionState = 2;
        false
    }
}

/// The world the movement bodies ask (the game's: cls_move_host.rs). Units, classes and goals are their objects'
/// addresses; 0 is NULL.
pub trait MoveHost {
    fn flee_sight(&mut self, unit: u64) -> (Option<f32>, std::sync::Arc<crate::world::game_hooks::SharedWorld>);
    /// a unit's records and pointer members (`obj` an `EEUnit*`)
    fn unit(&mut self, obj: u64) -> EeUnitsUuUnit;
    /// a class object's record
    fn class(&mut self, class: u64) -> EeUnitsUnitClassFields;
    /// The inner collision sphere only while moving in a melee class.
    fn melee_sphere(&mut self, obj: u64) -> Option<f32>;
    fn motion<R>(&mut self, obj: u64, f: impl FnOnce(Motion<'_>) -> R) -> Option<R>;
    fn edit_cx(&mut self, obj: u64, f: impl FnOnce(&mut EeUnitsComplexUnitFields)) {
        self.motion(obj, |motion| f(motion.cx));
    }
    fn unit_class_fields(&mut self, obj: u64) -> EeUnitsUnitClassFields;
    fn unit_tile(&mut self, obj: u64) -> Tile;
    /// `obj->GetPosition(out)` (virtual)
    fn position(&mut self, obj: u64) -> Ge3DPoint;
    /// the unit's `mPhysicalModel.GetLocation()`
    fn location(&mut self, unit: u64) -> GeTransformation;
    /// `gWorld.mMap->GetTile(x, y)` (0: off the map); its height; its unit nodes' units in order (0 for a NULL one)
    fn map_tile(&mut self, x: i32, y: i32) -> u64;
    fn tile_height(&mut self, tile: u64) -> f32;
    fn tile_units(&mut self, tile: u64) -> Vec<u64>;
    /// `gWorld.mMap->GetClosestTile(&point, &x, &y)`'s height (None: no tile)
    fn closest_tile_height(&mut self, point: Ge3DPoint) -> Option<f32>;
    /// `obj->IsPassableBy(by)`
    fn passable_by(&mut self, obj: u64, by: u64) -> bool;
    /// the unit utilities (their UUTL notes): `EECanStandOn`, `EEIsTileTopAbove(x, y, 0, &wall, true)`,
    /// `EEGetUnitTiles(unit, out, margin)`, `EEGetTileLine(.., ends, thin)`, `EEMoveInDirection`, `EETurnAway`
    fn can_stand_on(&mut self, tile: Tile, unit: u64) -> bool;
    fn tile_top_above(&mut self, x: i32, y: i32) -> bool;
    fn unit_tiles(&mut self, unit: u64, margin: f32) -> Vec<Tile>;
    fn tile_line(
        &mut self,
        capture: &crate::units::uu_line::CombatCapture,
        from: Tile,
        to: Tile,
        ends: bool,
        thin: bool,
    ) -> Vec<Tile>;
    fn move_in_direction(
        &mut self,
        recording: &crate::app::capture::Recording,
        x: f32,
        y: f32,
        direction: i32,
        distance: i32,
    ) -> [f32; 2];
    fn turn_away(&mut self, shared: &crate::world::game_hooks::SharedWorld, direction: i32, spread: bool) -> i32;
    /// `EEGetPursuerOf(unit)`, `EEGetDirectionTo(from, to)`, the unit's `GetLineOfSight()`, `GetMaxVelocity()`,
    /// `GetMaxAngularVelocity()`, `gPhysics->GetRandom(1, 2)`
    fn pursuer_of(&mut self, unit: u64) -> u64;
    fn direction_to(&mut self, recording: &crate::app::capture::Recording, from: u64, to: u64) -> i32;
    fn path_stride(&mut self, unit: u64) -> PathStride;
    fn random_1_2(&mut self, random: &ee_base::random::RandomStream) -> i32;
    /// the unit's `mGoalState`, `mActiveGoal`, `mBlockingUnit`, `mLastAttacker` (released and cleared by
    /// `clear_last_attacker`)
    fn goal(&mut self, unit: u64) -> u64;
    fn active_goal(&mut self, unit: u64) -> u64;
    fn blocking_unit(&mut self, unit: u64) -> (u64, crate::units::uu_line::CombatCapture);
    fn last_attacker(&mut self, unit: u64) -> u64;
    fn clear_last_attacker(&mut self, unit: u64);
    /// a goal's `mKind`, `GetGoalLocation`, `GetDestination(unit)`, `mB1C`, `mB1D`, `mPathAttempts += n`, the
    /// attack's `GetSidestepCount`/`SetSidestepCount`, `GetAttackTarget()->GetComplexUnit()`, the location goal's
    /// `GetIsAutoWaypoint`, `GetGroupPathState`/`SetGroupPathState`; a gather goal on wood (`EEGatherGoalCast`)
    fn goal_base(&mut self, goal: u64) -> crate::units::goal_obj::GoalBaseSnapshot;
    fn goal_location(&mut self, goal: u64) -> Ge3DPoint;
    /// `GetDestination` reads its out point as an input too (EEUGRust's `PointOut`): `from` is the point it is given
    fn goal_destination(&mut self, goal: u64, unit: u64, from: Ge3DPoint) -> Ge3DPoint;
    fn sidestep_count(&mut self, goal: u64) -> u32;
    fn sidestep(&mut self, attack: u64, change: Sidestep);
    fn attack_target(&mut self, goal: u64) -> u64;
    fn stop_and_check_wood(&mut self, unit: u64, goal: u64) -> bool;
    /// `IgnoreTarget(target)`, the melee retarget (`EEFindNewTarget` over `EEFOFindNewTargetInMeleeRange(unit,
    /// target)`, from the unit's tile, with the attack goal), `SetBlockingUnit`, `DropPath`, `AddWaypoint`, the
    /// waypoints' count and location `i`, `GetSecondWaypoint` (Some when 0), `NextWaypoint()`,
    /// `GetNextWaypointPoint`, `GetQueueGoals(0).size()`, `DistanceSquared3D`
    fn ignore_target(&mut self, unit: u64, target: u64);
    fn melee_retarget(&mut self, unit: u64, target: u64, attack: u64) -> bool;
    fn set_blocking_unit(&mut self, unit: u64, blocker: u64);
    fn drop_path(&mut self, unit: u64);
    fn add_waypoint(&mut self, unit: u64, point: Ge3DPoint, snap: bool);
    fn waypoints(&mut self, unit: u64) -> i32;
    fn waypoint(&mut self, unit: u64, index: i32) -> Ge3DPoint;
    fn second_waypoint(&mut self, unit: u64) -> Option<Ge3DPoint>;
    fn next_waypoint(&mut self, unit: u64);
    fn distance_squared_3d(&mut self, unit: u64, point: Ge3DPoint) -> f32;
    /// `mBoundedPathTiles.clear()` / `push_back`
    fn clear_bounded_tiles(&mut self, unit: u64);
    fn push_bounded_tile(&mut self, unit: u64, tile: Tile);
    /// `gPathManager.FindBoundedPath(unit, map, kind, unit tile, to, out, 50, true, &reached)`'s path;
    /// `EEPathManager::MergeWaypoints(path, unit->mWaypoints, 0)`
    fn find_bounded_path(&mut self, unit: u64, kind: i32, to: Tile) -> Vec<Ge3DPoint>;
    fn merge_waypoints(&mut self, unit: u64, path: &mut Vec<Ge3DPoint>);
    /// `StartAction`, the class's `ActionChanged(unit)`, `UpdateWaterState(true)`,
    /// `gPathManager.CancelPaths(unit, true)`, `mInitialContactLocation = point`
    fn start_action(&mut self, unit: u64, action: i32);
    fn action_changed(&mut self, class: u64, unit: u64);
    fn update_water_state(&mut self, unit: u64);
    fn cancel_paths(&mut self, unit: u64);
    /// Stamp the initial heading and advance the group path state before
    /// checking enemy avoidance. Charge the attempt after that callback.
    fn request_path(&mut self, unit: u64, goal: u64, to: Tile, location: &GeTransformation);
    /// `SetGoal(EEUGRust::NewLocation(GE2DPoint(x, y), true, true, false, 0, false, 0), keep, 0)`
    fn flee_goal(&mut self, unit: u64, to: [f32; 2], keep: bool);
}

/// The records a body reads and writes in place.
fn set_collision_state<H: MoveHost + ?Sized>(h: &mut H, obj: u64, v: u16) {
    h.edit_cx(obj, |cx| {
        if cx.mCollisionState != v {
            cx.mCollisionState = v;
        }
    });
}

fn class_rec<H: MoveHost + ?Sized>(h: &mut H, class: u64) -> EeUnitsUnitClassFields {
    h.class(class)
}

fn floor_tile(p: Ge3DPoint) -> Tile {
    [floor(p.x), floor(p.y)]
}

/// The sidestep's side test: the tile's unit count, or the squeeze when the tile is a diagonal step past two
/// raised corners (`None`: the side cannot be stood on).
fn side_count<H: MoveHost + ?Sized>(h: &mut H, obj: u64, at: Tile, count: &mut i32) -> Option<bool> {
    if !h.can_stand_on(at, obj) {
        return None;
    }
    let t = h.unit_tile(obj);
    if (at[0] - t[0]).abs() == 1
        && (at[1] - t[1]).abs() == 1
        && h.tile_top_above(at[0], t[1])
        && h.tile_top_above(t[0], at[1])
    {
        *count = MV_SQUEEZED;
        return Some(true);
    }
    let tile = h.map_tile(at[0], at[1]);
    *count = count.wrapping_add(h.tile_units(tile).len() as i32);
    Some(false)
}

/// `EEUnitClass::FindPath(unit)` (`class` the `this`).
pub fn find_path<H: MoveHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let goal = h.goal(unit);
    let attack = h.active_goal(unit);
    let position = h.position(unit);
    // the C++'s one point: the goal's location, later the destination's input
    let mut located = Ge3DPoint::default();
    if goal != 0 {
        let goal_point = h.goal_location(goal);
        located = goal_point;
        if let Some(sphere) =
            h.melee_sphere(unit).filter(|_| attack != 0 && i32::from(h.goal_base(attack).kind) == MV_GOAL_ATTACK_UNIT)
        {
            let range = sphere + sphere + 5.0;
            let first = if goal_point.x > 0.1 && position.distance_to_squared(goal_point) < range * range {
                let first = h.sidestep_count(attack) < 1;
                h.drop_path(unit);
                first
            } else {
                false
            };
            if first {
                sidestep(h, class, unit, goal, attack, goal_point);
                return;
            }
        }
    }
    if attack != 0 && i32::from(h.goal_base(attack).kind) == MV_GOAL_ATTACK_UNIT {
        h.sidestep(attack, Sidestep::Reset);
    }
    let domains = h.unit_class_fields(unit).mDomains;
    let count = h.waypoints(unit);
    let mut goal_point = if count != 0 && (domains & MV_MOVEMENT_SEA == 0 || count >= 3) {
        h.waypoint(unit, 0)
    } else if goal != 0 {
        h.goal_destination(goal, unit, located)
    } else {
        h.position(unit)
    };
    let mut tile = floor_tile(goal_point);
    if h.motion(unit, |motion| motion.arrive(tile)).unwrap_or(tile == [0, 0]) {
        h.set_blocking_unit(unit, 0);
        set_collision_state(h, unit, 8);
        return;
    }
    h.clear_bounded_tiles(unit);
    let index = if class_rec(h, class).mDomains & (MV_MOVEMENT_AIR | MV_MOVEMENT_SEA) == 0 {
        if count > 7 {
            7
        } else {
            count - 1
        }
    } else {
        let mut found = count - 1;
        for i in 0..count {
            let p = h.waypoint(unit, i);
            if h.distance_squared_3d(unit, p) >= MV_MIN_WAYPOINT_DISTANCE_SQUARED {
                found = i;
                break;
            }
        }
        found
    };
    let (carrier, capture) = h.blocking_unit(unit);
    if carrier != 0 {
        if h.unit_class_fields(carrier).mInnerCollisionSphere >= 2.0 {
            for t in h.unit_tiles(carrier, 0.0) {
                h.push_bounded_tile(unit, t);
            }
        } else {
            let ct = h.unit_tile(carrier);
            h.push_bounded_tile(unit, ct);
        }
    }
    h.edit_cx(unit, |cx| cx.mCollisionResolutionCount = 0.0);
    h.set_blocking_unit(unit, 0);
    let from = [floor_unsigned(position.x) as i32, floor_unsigned(position.y) as i32];
    let to = [floor_unsigned(goal_point.x) as i32, floor_unsigned(goal_point.y) as i32];
    let mut line = h.tile_line(&capture, from, to, false, true);
    if (from[0] - to[0]).abs() == 1 && (from[1] - to[1]).abs() == 1 {
        line.push([from[0], to[1]]);
        line.push([to[0], from[1]]);
    }
    if count > 1 {
        line.push(floor_tile(h.waypoint(unit, 0)));
    }
    goal_point = if index >= 0 { h.waypoint(unit, index) } else { h.position(unit) };
    tile = floor_tile(goal_point);
    for t in line {
        if t[0] != tile[0] || t[1] != tile[1] {
            h.push_bounded_tile(unit, t);
        }
    }
    let unit_domains = h.unit_class_fields(unit).mDomains;
    let kind = if unit_domains & MV_MOVEMENT_SEA == 0 {
        if unit_domains & MV_MOVEMENT_SPACE != 0 {
            16
        } else {
            1
        }
    } else {
        2
    };
    let mut path = h.find_bounded_path(unit, kind, tile);
    if path.len() > 1 {
        let last = *path.last().expect("a path");
        if floor(last.x) == tile[0] && floor(last.y) == tile[1] {
            path.pop();
            path.push(goal_point);
            h.merge_waypoints(unit, &mut path);
            h.drop_path(unit);
            let here = h.unit_tile(unit);
            let start = usize::from(floor(path[0].x) == here[0] && floor(path[0].y) == here[1]);
            for p in path.iter().take(path.len() - 1).skip(start) {
                h.add_waypoint(unit, *p, false);
            }
            arrived_moving(h, unit);
            return;
        }
        let count = h.waypoints(unit);
        if count > 1 {
            let p = h.waypoint(unit, count - 2);
            if floor(p.x) == tile[0] && floor(p.y) == tile[1] {
                h.merge_waypoints(unit, &mut path);
                h.drop_path(unit);
                for p in &path {
                    h.add_waypoint(unit, *p, false);
                }
                arrived_moving(h, unit);
                return;
            }
        }
    }
    if h.motion(unit, |motion| motion.repeated_collision()).unwrap_or(false) {
        h.set_blocking_unit(unit, 0);
        let action = if h.stop_and_check_wood(unit, goal) { MV_ACTION_FIND_NEW_RESOURCE } else { MV_ACTION_IDLE };
        h.start_action(unit, action);
        let unit_class = h.unit(unit).class_obj;
        h.action_changed(unit_class, unit);
        set_collision_state(h, unit, 0);
    }
}

/// `SetHasArrived(false)` and collision state 1 after a new path.
fn arrived_moving<H: MoveHost + ?Sized>(h: &mut H, unit: u64) {
    h.edit_cx(unit, |cx| {
        cx.mHasArrived = false;
        if cx.mCollisionState != 1 {
            cx.mCollisionState = 1;
        }
    });
}

/// `FindPath`'s melee sidestep: retarget, else step to the side with fewer units beside the unit and its goal.
fn sidestep<H: MoveHost + ?Sized>(h: &mut H, class: u64, unit: u64, goal: u64, attack: u64, mut goal_point: Ge3DPoint) {
    let target = h.attack_target(attack);
    let target_is_wall = h.unit_class_fields(target).mIsWall;
    if target_is_wall || !h.goal_base(goal).b1c {
        h.ignore_target(unit, target);
        if h.melee_retarget(unit, target, attack) {
            h.sidestep(attack, Sidestep::Reset);
            return;
        }
    }
    h.edit_cx(unit, |cx| cx.mCollisionResolutionCount = 0.0);
    h.set_blocking_unit(unit, 0);
    let mut position = h.position(unit);
    let radius = h.unit_class_fields(unit).mInnerCollisionSphere;
    let mut side = GeVector::new(-(goal_point.y - position.y), goal_point.x - position.x, 0.0);
    let mut left = 0i32;
    let mut right = 0i32;
    side.normalize();
    let scale = radius + radius;
    side.x *= scale;
    side.y *= scale;
    side.z *= scale;
    // the left side: beside the unit, then beside the goal
    position.y += side.y;
    position.x += side.x;
    let left_squeezed = side_count(h, unit, floor_tile(position), &mut left) == Some(true);
    goal_point.y += side.y;
    goal_point.x += side.x;
    if !left_squeezed {
        side_count(h, unit, floor_tile(goal_point), &mut left);
    }
    // the right side (a squeeze beside the unit settles it)
    position.y -= side.y + side.y;
    position.x -= side.x + side.x;
    let squeezed = side_count(h, unit, floor_tile(position), &mut right) == Some(true);
    if !squeezed {
        goal_point.y -= side.y + side.y;
        goal_point.x -= side.x + side.x;
        side_count(h, unit, floor_tile(goal_point), &mut right);
    }
    if right < left && right != MV_SQUEEZED {
        h.add_waypoint(unit, position, false);
    } else if left != MV_SQUEEZED {
        position.y += side.y + side.y;
        position.x += side.x + side.x;
        h.add_waypoint(unit, position, false);
        goal_point.y += side.y + side.y;
        goal_point.x += side.x + side.x;
    } else {
        h.sidestep(attack, Sidestep::Blocked);
        find_path(h, class, unit);
        return;
    }
    h.add_waypoint(unit, goal_point, false);
    h.sidestep(attack, Sidestep::Completed { path: goal });
}

/// Walks a tile's unit nodes while `stop` is false: the last node's unit becomes the blocker, and a unit that does
/// not let the walker pass stops the walk (the C++'s `for (node; node && !flag; ...)`).
fn blocked_on<H: MoveHost + ?Sized>(h: &mut H, tile: u64, unit: u64, blocker: &mut u64) -> bool {
    for other in h.tile_units(tile) {
        *blocker = other;
        if other != 0 && !h.passable_by(other, unit) {
            return true;
        }
    }
    false
}

/// `EEUnitClass::NextWaypoint(unit)`: a land unit whose next waypoint's tile is blocked, or whose diagonal step
/// cuts two blocked corners, notes the blocker (collision state 2); then the unit's `NextWaypoint()`.
pub fn next_waypoint<H: MoveHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let mut first_corner = false;
    let mut second_corner = false;
    let mut blocker = 0u64;
    let mut blocked = false;
    if class_rec(h, class).mDomains & MV_MOVEMENT_LAND != 0 {
        if let Some(next) = h.second_waypoint(unit) {
            let tile = h.map_tile(floor(next.x), floor(next.y));
            if tile != 0 {
                blocked = blocked_on(h, tile, unit, &mut blocker);
            }
            if !blocked {
                let here = h.unit(unit).location;
                if (floor(here[0]) - floor(next.x)).abs() == 1 && (floor(here[1]) - floor(next.y)).abs() == 1 {
                    let tile = h.map_tile(floor(here[0]), floor(next.y));
                    first_corner = tile == 0 || blocked_on(h, tile, unit, &mut blocker);
                    if first_corner {
                        let tile = h.map_tile(floor(next.x), floor(here[1]));
                        second_corner = tile == 0 || blocked_on(h, tile, unit, &mut blocker);
                    }
                }
            }
            if blocked || first_corner && second_corner {
                h.set_blocking_unit(unit, blocker);
                set_collision_state(h, unit, 2);
            }
        }
    }
    h.next_waypoint(unit);
}

/// `EEUnitClass::BaseHasArrived(unit, value)`: whether the unit has reached its current waypoint, given the
/// distance left.
pub(super) fn base_has_arrived(world: &crate::World, unit: &crate::world::Unit, radius: f32, value: f32) -> bool {
    if unit.complex.mCollisionState == 8 {
        return true;
    }
    let path = unit.waypoints.as_deref();
    let count = path.map_or(0, |list| list.len() as i32);
    let intermediate = count > 1
        || unit.complex.mGoalState.and_then(|id| world.goals().get(id)).is_some_and(|goal| {
            let kind = i32::from(goal.kind);
            kind == MV_GOAL_EXPLORE
                || (kind == MV_GOAL_LOCATION && unit.owned_goal_queue(0).is_some_and(|q| q.goals.len() as i32 > 1))
        });
    if !intermediate {
        return count == 1 && value < 0.05;
    }
    let location = path.and_then(|list| list.front()).map_or_else(Ge3DPoint::default, |point| Ge3DPoint {
        x: point.location[0],
        y: point.location[1],
        z: 0.0,
    });
    value <= radius && ([unit.rts.mTileX, unit.rts.mTileY] == floor_tile(location) || value < 0.05)
}

/// `EEUnitClass::AddWaypointAt(unit, x, y, z, snap)`: a waypoint `z` above the tile's ground (on water at `z`);
/// off the map it snaps to the closest tile or is dropped.
pub fn add_waypoint_at<H: MoveHost + ?Sized>(h: &mut H, unit: u64, x: f32, y: f32, z: f32, snap: bool) {
    let tile = h.map_tile(floor(x), floor(y));
    let height = if tile != 0 {
        h.tile_height(tile)
    } else {
        if !snap {
            return;
        }
        match h.closest_tile_height(Ge3DPoint { x, y, z }) {
            Some(height) => height,
            None => return,
        }
    };
    let z = if height >= 0.0 { height + z } else { z };
    h.add_waypoint(unit, Ge3DPoint { x, y, z }, snap);
}

/// `EEUnitClass::PathToward(unit, from, to, snap)`: waypoints along the line at turning-radius steps and cruise
/// altitude (a near point: one waypoint).
pub fn path_toward<H: MoveHost + ?Sized>(h: &mut H, unit: u64, from: Ge3DPoint, to: Ge3DPoint, snap: bool) {
    let PathStride { step, height } = h.path_stride(unit);
    let direction = GeVector::new(to.x - from.x, to.y - from.y, 0.0);
    if direction.magnitude_squared() > MV_NEAR * MV_NEAR {
        let mut points = Vec::new();
        from.interpolate_to(to, step, |p| points.push(p));
        for p in points.iter().skip(1) {
            add_waypoint_at(h, unit, p.x, p.y, height, snap);
        }
    } else {
        add_waypoint_at(h, unit, to.x, to.y, to.z, snap);
    }
}

/// Options fixed before the player's avoidance query can reenter movement.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct PathOptions {
    pub revs: i32,
    pub graph: bool,
    pub arg8: bool,
}

impl PathOptions {
    fn prepare(location: bool, b1d: bool, auto_waypoint: bool, group_path_state: &mut u8) -> Self {
        let graph = !(b1d || location && auto_waypoint);
        if location && *group_path_state == 1 {
            *group_path_state = 2;
            Self { revs: 15, graph, arg8: false }
        } else {
            Self { revs: -1, graph, arg8: location && !graph }
        }
    }
}

fn set_first_contact(cx: &mut EeUnitsComplexUnitFields, location: &GeTransformation) -> bool {
    if cx.mInitialContactHeading != MV_HEADING_UNSET {
        return false;
    }
    let position = Ge3DPoint { x: location.x(), y: location.y(), z: 0.0 };
    let direction = location.apply_vector(GeVector::new(0.0, 1.0, 0.0));
    let heading = um_arctan2(-direction.x, direction.y);
    if cx.mInitialContactLocation != position {
        cx.mInitialContactLocation = position;
    }
    if cx.mInitialContactHeading != heading {
        cx.mInitialContactHeading = heading;
    }
    true
}

/// Only computer players run an avoidance callback. It can change the unit
/// or recycle the goal, so defer both the tile read and attempt until it returns.
#[derive(Debug, PartialEq)]
pub(super) enum PathOrigin {
    Ready((i32, i32)),
    CheckAvoidance(u64),
}

impl crate::units::step::UnitStep<'_> {
    /// Use the originally requested goal even if destination callbacks have
    /// changed the current queue. Never follow a recycled slot.
    pub(super) fn begin_path_request(self, goal: u64, location: &GeTransformation) -> (PathOrigin, PathOptions) {
        let owner = self.key.and_then(|key| self.world.units_mut().get_mut(key)).and_then(|unit| {
            set_first_contact(&mut unit.complex, location);
            unit.rts.mPlayer
        });
        let player = crate::units::rec::player_handle_in(self.world, owner);
        let record = self.world.goals_mut().get_raw_mut(goal);
        let b1d = record.as_ref().is_some_and(|g| g.b1d);
        let location_order = record.filter(|g| i32::from(g.kind) == MV_GOAL_LOCATION);
        let options = match location_order {
            Some(g) => match &mut g.state {
                crate::world::GoalKind::Location(l) => {
                    PathOptions::prepare(true, b1d, l.auto_waypoint, &mut l.group_path_state)
                }
                _ => PathOptions::prepare(true, b1d, false, &mut 0),
            },
            None => PathOptions::prepare(false, b1d, false, &mut 0),
        };
        let origin = if self
            .world
            .player_by_handle(player)
            .is_some_and(|p| p.kind.mKind == crate::units::player_kind::EeUnitsPlayerKindTag::Computer)
        {
            PathOrigin::CheckAvoidance(player)
        } else {
            PathOrigin::Ready(self.finish_path_request(goal))
        };
        (origin, options)
    }

    pub(super) fn finish_path_request(self, goal: u64) -> (i32, i32) {
        crate::units::goal_obj::goal_add_path_attempts_in(self.world, goal, 1);
        self.key.and_then(|id| self.world.units().get(id)).map_or((0, 0), |unit| (unit.rts.mTileX, unit.rts.mTileY))
    }
}

/// `EEUnitClass::PathToGoal(unit)`: a path request from the unit's tile to its goal (its paths cancelled when it
/// stands there), the start heading when unset; physics action 4 when it has no waypoints afterwards.
pub fn path_to_goal<H: MoveHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let goal = h.goal(unit);
    h.drop_path(unit);
    let goal_point = h.goal_destination(goal, unit, Ge3DPoint::default());
    if class_rec(h, class).mDomains & (MV_MOVEMENT_SEA | MV_MOVEMENT_SPACE) != 0 {
        h.update_water_state(unit);
    }
    if h.unit(unit).stats_max_velocity > 0.0 {
        let location = h.location(unit);
        let (x, y, z) = (location.x(), location.y(), location.z());
        if x == goal_point.x && y == goal_point.y && z == goal_point.z {
            h.cancel_paths(unit);
        } else {
            h.request_path(unit, goal, floor_tile(goal_point), &location);
        }
    }
    if h.waypoints(unit) == 0 {
        h.edit_cx(unit, |cx| {
            if cx.mCurrentPhysicsAction != 4 {
                cx.mCurrentPhysicsAction = 4;
            }
        });
    }
}

/// The flight of `Flee` and `FleeAttacker` from `enemy`: the first standable spot of up to 8 directions, true when
/// one was found (the goal set, the unit preparing to move).
fn flee_from<H: MoveHost + ?Sized>(h: &mut H, class: u64, unit: u64, enemy: u64, old_goal: u64) -> bool {
    let distance;
    let mut direction;
    let (sight, shared) = h.flee_sight(unit);
    if let Some(sight) = sight {
        distance = lrintf(sight * MV_FLEE_DISTANCE_SCALE);
        direction = h.direction_to(&shared.recording, unit, enemy);
        direction = h.turn_away(&shared, direction, true);
    } else {
        distance = h.random_1_2(&shared.random);
        direction = h.direction_to(&shared.recording, unit, enemy);
        direction = h.turn_away(&shared, direction, false);
    }
    let mut count = 0;
    let mut destination;
    loop {
        let here = h.unit(unit).location;
        destination = h.move_in_direction(&shared.recording, here[0], here[1], direction, distance);
        direction = direction.wrapping_add(1) % 8;
        count += 1;
        if count > 7 {
            break;
        }
        if h.can_stand_on([floor(destination[0]), floor(destination[1])], unit) {
            break;
        }
    }
    if count <= 7 {
        let keep = old_goal != 0 && i32::from(h.goal_base(old_goal).kind) == MV_GOAL_EXPLORE;
        h.flee_goal(unit, destination, keep);
        h.start_action(unit, MV_ACTION_PREPARE_TO_MOVE);
        h.action_changed(class, unit);
        return true;
    }
    false
}

/// Idles the unit through its own class (`mUnitClass->ActionChanged`).
fn idle<H: MoveHost + ?Sized>(h: &mut H, unit: u64) {
    h.start_action(unit, MV_ACTION_IDLE);
    let unit_class = h.unit(unit).class_obj;
    h.action_changed(unit_class, unit);
}

/// `EEUnitClass::Flee(unit)`: runs from the unit's pursuer, else idles.
pub fn flee<H: MoveHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let old_goal = h.goal(unit);
    let enemy = h.pursuer_of(unit);
    if enemy != 0 && flee_from(h, class, unit, enemy, old_goal) {
        return;
    }
    idle(h, unit);
}

/// `EEUnitClass::FleeAttacker(unit)`: runs from the last attacker (else the pursuer; neither: `Flee`), then
/// releases the last attacker.
pub fn flee_attacker<H: MoveHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let old_goal = h.goal(unit);
    let mut enemy = h.last_attacker(unit);
    if enemy == 0 {
        enemy = h.pursuer_of(unit);
    }
    if enemy != 0 {
        if !flee_from(h, class, unit, enemy, old_goal) {
            idle(h, unit);
        }
    } else {
        flee(h, class, unit);
    }
    h.clear_last_attacker(unit);
}

#[cfg(test)]
#[path = "cls_move_tests.rs"]
pub(crate) mod tests;
