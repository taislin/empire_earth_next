//! The movement bodies' host in the game ([`MoveHost`] over the unit utilities' world reads and the class bodies'
//! C++ switch, `ee_units_cls_host` in EEUnitClassTransports.cpp) and the entry points the `EEUnitClass` members
//! call (cls_move.rs). Absent from a test binary.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 on LP64: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use ee_base::math::types::{Ge3DPoint, GeTransformation};

use crate::units::cls_host::{ClsGame, EeUnitsClsIo};
use crate::units::cls_move::{self as mv, MoveHost};
use crate::units::unit_class_fields::EeUnitsUnitClassFields;
use crate::units::uu::{EeUnitsUuUnit, UuHost};
use crate::units::uu_ffi;
use crate::units::uu_host::Game;
use crate::units::uu_note::Note;
use crate::units::uu_tiles::Tile;
use crate::units::uu_world;

// ---- the host operations (`ee_units_cls_host`'s `op`, after cls_host.rs's)
/// `gWorld.mMap->GetClosestTile(io.p, ...)` (`io.list`: the tile's x and y, two `long`s)
pub const EE_UNITS_CLS_MV_CLOSEST_TILE: i32 = 39;
/// `EEGetPursuerOf(unit a)`
pub const EE_UNITS_CLS_MV_PURSUER: i32 = 40;
// (41 was the direction between two units' tiles: `direction_to`)
/// unit `a`'s `GetMaxVelocity()` into `io.p[0]` (c 0) or `GetMaxAngularVelocity()` (c 1)
pub const EE_UNITS_CLS_MV_MAX_VELOCITY: i32 = 43;
/// unit `a`'s `mGoalState`
pub const EE_UNITS_CLS_MV_GOAL: i32 = 45;
/// unit `a`'s `mLastAttacker = NULL`
pub const EE_UNITS_CLS_MV_CLEAR_LAST_ATTACKER: i32 = 46;
/// goal `b`'s `mKind`
pub const EE_UNITS_CLS_MV_GOAL_KIND: i32 = 47;
/// goal `b`'s `GetGoalLocation(io.p)`
pub const EE_UNITS_CLS_MV_GOAL_LOCATION: i32 = 48;
/// goal `b`'s `mB1C`
pub const EE_UNITS_CLS_MV_GOAL_FLAG: i32 = 49;
/// goal `b`'s `mPathAttempts += c`
pub const EE_UNITS_CLS_MV_PATH_ATTEMPTS: i32 = 50;
/// goal `b`'s `GetSidestepCount()`
pub const EE_UNITS_CLS_MV_SIDESTEP: i32 = 51;
/// goal `b`'s `GetAttackTarget()->GetComplexUnit()`
pub const EE_UNITS_CLS_MV_ATTACK_TARGET: i32 = 53;
/// unit `a`'s `IgnoreTarget(b)`
pub const EE_UNITS_CLS_MV_IGNORE_TARGET: i32 = 54;
/// `EEFindNewTarget` over `EEFOFindNewTargetInMeleeRange(a, b)` with attack goal `c` from `a`'s tile
// (55: the melee retarget, Rust's since units round 19)
/// unit `a`'s `SetBlockingUnit(b)`
pub const EE_UNITS_CLS_MV_SET_BLOCKING: i32 = 56;
/// unit `a`'s `AddWaypoint(io.p, c != 0)`
pub const EE_UNITS_CLS_MV_ADD_WAYPOINT: i32 = 57;
/// unit `a`'s `mWaypoints[c].mLocation` into `io.p`
pub const EE_UNITS_CLS_MV_WAYPOINT: i32 = 58;
/// unit `a`'s `GetSecondWaypoint(io.p)` (its answer: 0 when there is one)
pub const EE_UNITS_CLS_MV_SECOND_WAYPOINT: i32 = 59;
/// unit `a`'s `NextWaypoint()`
pub const EE_UNITS_CLS_MV_NEXT_WAYPOINT: i32 = 60;
/// unit `a`'s `DistanceSquared3D(io.p)` into `io.f`
pub const EE_UNITS_CLS_MV_DISTANCE_3D: i32 = 61;
/// unit `a`'s `mBoundedPathTiles.clear()`
pub const EE_UNITS_CLS_MV_BOUNDED: i32 = 62;
/// unit `a`'s `SetVelocity(io.f)`
pub const EE_UNITS_CLS_MV_SET_VELOCITY: i32 = 65;
/// unit `a`'s `StartAction(c)`
pub const EE_UNITS_CLS_MV_START_ACTION: i32 = 66;
/// class `b`'s `ActionChanged(unit a)`
pub const EE_UNITS_CLS_MV_ACTION_CHANGED: i32 = 67;
/// unit `a`'s `UpdateWaterState(true)`
pub const EE_UNITS_CLS_MV_UPDATE_WATER_STATE: i32 = 68;
/// unit `a`'s `mInitialContactLocation = io.p`
pub const EE_UNITS_CLS_MV_INITIAL_CONTACT: i32 = 70;
/// unit `a`'s player's `AvoidsEnemies(a)` (a virtual: the computer player's CPEV record)
pub const EE_UNITS_CLS_MV_AVOIDS_ENEMIES: i32 = 71;
/// unit `a`'s flight goal to `(io.p[0], io.p[1])`, keeping the current goal when `c`
pub const EE_UNITS_CLS_MV_FLEE_GOAL: i32 = 72;
/// `unit->mActiveGoal`
pub const EE_UNITS_CLS_MV_ACTIVE_GOAL: i32 = 200;
/// `unit->mBlockingUnit`
pub const EE_UNITS_CLS_MV_BLOCKING_UNIT: i32 = 201;
/// `unit->mLastAttacker`
pub const EE_UNITS_CLS_MV_LAST_ATTACKER: i32 = 202;
/// `unit->mLastAttacker->Dereference()`
pub const EE_UNITS_CLS_MV_DEREFERENCE_LAST_ATTACKER: i32 = 203;
/// goal `b`'s `GetDestination(unit, io.p)`
pub const EE_UNITS_CLS_MV_GOAL_DESTINATION: i32 = 205;
/// goal `b`'s `mB1D`
pub const EE_UNITS_CLS_MV_GOAL_B1D: i32 = 206;
/// goal `b`'s `GetIsAutoWaypoint()`
pub const EE_UNITS_CLS_MV_AUTO_WAYPOINT: i32 = 207;
/// goal `b`'s `GetGroupPathState()`
pub const EE_UNITS_CLS_MV_GROUP_PATH_STATE: i32 = 208;
/// `EEGatherGoalCast(goal b)`
pub const EE_UNITS_CLS_MV_GATHER_GOAL: i32 = 209;
/// gather goal `b`'s `GetGatherResource()`
pub const EE_UNITS_CLS_MV_GATHER_RESOURCE: i32 = 210;
/// unit `b`'s `mResourceType == kResourceWood`
pub const EE_UNITS_CLS_MV_RESOURCE_IS_WOOD: i32 = 211;
/// `unit->mBoundedPathTiles.push_back((io.a, io.b))`
pub const EE_UNITS_CLS_MV_PUSH_BOUNDED: i32 = 213;
/// `unit->mInitialContactLocation != io.p`
pub const EE_UNITS_CLS_MV_CONTACT_DIFFERS: i32 = 214;

impl ClsGame {
    fn mv(&mut self, op: i32, a: u64, b: u64, c: i64) -> (i64, EeUnitsClsIo) {
        let mut io = EeUnitsClsIo::default();
        let r = self.call(op, a, b, c, 0, &mut io);
        (r, io)
    }
    fn mv_p(&mut self, op: i32, a: u64, b: u64, c: i64, p: Ge3DPoint) -> (i64, EeUnitsClsIo) {
        let mut io = EeUnitsClsIo { p: [p.x, p.y, p.z], ..Default::default() };
        let r = self.call(op, a, b, c, 0, &mut io);
        (r, io)
    }
}

/// A unit's tile (`GetTileX()`, `GetTileY()`).
fn tile_of(unit: u64) -> (i32, i32) {
    crate::units::rec::with_unit(unit, |u| (u.rts.mTileX, u.rts.mTileY)).unwrap_or((0, 0))
}

/// A unit's player's id (`mPlayer->GetPlayerID()`).
fn player_of(unit: u64) -> i64 {
    crate::units::host_fwd::with_unit_and_class(unit, |w, u, _| {
        u.rts.mPlayer.and_then(|id| w.player(id)).map(|pl| i64::from(pl.raw_id()))
    })
    .flatten()
    .unwrap_or(0)
}

fn point(p: [f32; 3]) -> Ge3DPoint {
    Ge3DPoint { x: p[0], y: p[1], z: p[2] }
}

impl MoveHost for ClsGame {
    fn unit(&mut self, obj: u64) -> EeUnitsUuUnit {
        self.0.unit(obj)
    }
    fn class(&mut self, class: u64) -> EeUnitsUnitClassFields {
        crate::units::host_fwd::class_fields_opt(class).unwrap_or_default()
    }
    fn cx(&mut self, obj: u64) -> crate::world::unit_fields::EeUnitsComplexUnitFields {
        crate::units::rec::with_unit(obj, |u| u.complex.clone()).unwrap_or_default()
    }
    fn edit_cx(&mut self, obj: u64, f: &mut dyn FnMut(&mut crate::world::unit_fields::EeUnitsComplexUnitFields)) {
        crate::units::rec::with_unit_mut(obj, |u| f(&mut u.complex));
    }
    fn unit_class_fields(&mut self, obj: u64) -> EeUnitsUnitClassFields {
        crate::units::host_fwd::with_unit_and_class(obj, |_, _, cls| cls.map(|c| c.fields))
            .flatten()
            .unwrap_or_default()
    }
    fn unit_tile(&mut self, obj: u64) -> Tile {
        crate::units::rec::with_unit(obj, |u| [u.rts.mTileX, u.rts.mTileY]).unwrap_or([0, 0])
    }
    fn position(&mut self, obj: u64) -> Ge3DPoint {
        point(self.0.position(obj))
    }
    fn location(&mut self, unit: u64) -> GeTransformation {
        self.0.location(unit)
    }
    fn map_tile(&mut self, x: i32, y: i32) -> u64 {
        let map = self.0.map();
        self.0.map_tile(map, x, y)
    }
    fn tile_height(&mut self, tile: u64) -> f32 {
        self.0.tile_height(tile)
    }
    fn tile_units(&mut self, tile: u64) -> Vec<u64> {
        let mut out = Vec::new();
        if tile != 0 {
            self.0.tile_units(tile, &mut out);
        }
        out
    }
    fn closest_tile_height(&mut self, p: Ge3DPoint) -> Option<f32> {
        // the closest tile's x and y (not read) into a local pair (io.list)
        let mut xy: [i32; 2] = [0; 2];
        let mut io = EeUnitsClsIo { p: [p.x, p.y, p.z], list: xy.as_mut_ptr().cast(), ..Default::default() };
        let tile = self.call(EE_UNITS_CLS_MV_CLOSEST_TILE, 0, 0, 0, 0, &mut io) as u64;
        (tile != 0).then(|| self.0.tile_height(tile))
    }
    fn passable_by(&mut self, obj: u64, by: u64) -> bool {
        self.0.passable_by(obj, by)
    }
    fn can_stand_on(&mut self, tile: Tile, unit: u64) -> bool {
        uu_ffi::ee_units_uu_can_stand_on(tile[0], tile[1], unit) != 0
    }
    fn tile_top_above(&mut self, x: i32, y: i32) -> bool {
        uu_ffi::tile_top_above(x, y, 0.0, true).0
    }
    fn unit_tiles(&mut self, unit: u64, margin: f32) -> Vec<Tile> {
        // `EEGetUnitTiles` (53) on an empty vector, noted as its entry point notes it
        let n = Note::begin(53);
        let mut tiles = Vec::new();
        n.u(unit).f(margin).t(&tiles);
        uu_world::unit_tiles(&mut Game, unit, &mut tiles, margin);
        n.t(&tiles);
        tiles
    }
    fn tile_line(&mut self, from: Tile, to: Tile, ends: bool, thin: bool) -> Vec<Tile> {
        self.0.tile_line(from[0], from[1], to[0], to[1], ends, thin)
    }
    fn move_in_direction(&mut self, x: f32, y: f32, direction: i32, distance: i32) -> [f32; 2] {
        uu_ffi::move_in_direction(x, y, direction, distance)
    }
    fn turn_away(&mut self, direction: i32, spread: bool) -> i32 {
        uu_ffi::ee_units_uu_turn_away(direction, i32::from(spread))
    }
    fn pursuer_of(&mut self, unit: u64) -> u64 {
        self.mv(EE_UNITS_CLS_MV_PURSUER, unit, 0, 0).0 as u64
    }
    fn direction_to(&mut self, from: u64, to: u64) -> i32 {
        // `EEGetDirectionTo` of the two units' tiles (its UUNT note)
        let tile = tile_of;
        let (a, b) = (tile(from), tile(to));
        uu_ffi::ee_units_uu_tile_direction(a.0, a.1, b.0, b.1)
    }
    fn line_of_sight(&mut self, unit: u64) -> f32 {
        crate::units::unit_geom::with_unit(unit, crate::units::unit_geom::line_of_sight).expect("a live unit")
    }
    fn max_velocity(&mut self, unit: u64) -> f32 {
        self.mv(EE_UNITS_CLS_MV_MAX_VELOCITY, unit, 0, 0).1.p[0]
    }
    fn max_angular_velocity(&mut self, unit: u64) -> f32 {
        self.mv(EE_UNITS_CLS_MV_MAX_VELOCITY, unit, 0, 1).1.p[0]
    }
    fn random_1_2(&mut self) -> i32 {
        crate::units::uu_direct::with_game(|g| g.random_long(1, 2))
    }
    fn goal(&mut self, unit: u64) -> u64 {
        self.mv(EE_UNITS_CLS_MV_GOAL, unit, 0, 0).0 as u64
    }
    fn active_goal(&mut self, unit: u64) -> u64 {
        self.mv(EE_UNITS_CLS_MV_ACTIVE_GOAL, unit, 0, 0).0 as u64
    }
    fn blocking_unit(&mut self, unit: u64) -> u64 {
        self.mv(EE_UNITS_CLS_MV_BLOCKING_UNIT, unit, 0, 0).0 as u64
    }
    fn last_attacker(&mut self, unit: u64) -> u64 {
        self.mv(EE_UNITS_CLS_MV_LAST_ATTACKER, unit, 0, 0).0 as u64
    }
    fn clear_last_attacker(&mut self, unit: u64) {
        if self.mv(EE_UNITS_CLS_MV_LAST_ATTACKER, unit, 0, 0).0 != 0 {
            self.mv(EE_UNITS_CLS_MV_DEREFERENCE_LAST_ATTACKER, unit, 0, 0);
        }
        self.mv(EE_UNITS_CLS_MV_CLEAR_LAST_ATTACKER, unit, 0, 0);
    }
    fn goal_kind(&mut self, goal: u64) -> i32 {
        self.mv(EE_UNITS_CLS_MV_GOAL_KIND, 0, goal, 0).0 as i32
    }
    fn goal_location(&mut self, goal: u64) -> Ge3DPoint {
        point(self.mv(EE_UNITS_CLS_MV_GOAL_LOCATION, 0, goal, 0).1.p)
    }
    fn goal_destination(&mut self, goal: u64, unit: u64, from: Ge3DPoint) -> Ge3DPoint {
        point(self.mv_p(EE_UNITS_CLS_MV_GOAL_DESTINATION, unit, goal, 0, from).1.p)
    }
    fn goal_flag(&mut self, goal: u64, b1d: bool) -> bool {
        self.mv(if b1d { EE_UNITS_CLS_MV_GOAL_B1D } else { EE_UNITS_CLS_MV_GOAL_FLAG }, 0, goal, 0).0 != 0
    }
    fn add_path_attempts(&mut self, goal: u64, n: i32) {
        self.mv(EE_UNITS_CLS_MV_PATH_ATTEMPTS, 0, goal, i64::from(n));
    }
    fn sidestep_count(&mut self, goal: u64) -> u32 {
        self.mv(EE_UNITS_CLS_MV_SIDESTEP, 0, goal, 0).0 as u32
    }
    fn set_sidestep_count(&mut self, goal: u64, n: u32) {
        crate::combat::goal_attack::ee_combat_attack_set_field(goal, 1, u64::from(n));
    }
    fn attack_target(&mut self, goal: u64) -> u64 {
        self.mv(EE_UNITS_CLS_MV_ATTACK_TARGET, 0, goal, 0).0 as u64
    }
    fn auto_waypoint(&mut self, goal: u64) -> bool {
        self.mv(EE_UNITS_CLS_MV_AUTO_WAYPOINT, 0, goal, 0).0 != 0
    }
    fn group_path_state(&mut self, goal: u64) -> u8 {
        self.mv(EE_UNITS_CLS_MV_GROUP_PATH_STATE, 0, goal, 0).0 as u8
    }
    fn set_group_path_state(&mut self, goal: u64, state: u8) {
        crate::units::goal_calls::ee_units_location_goal_set_group(goal, 1, state);
    }
    fn gathers_wood(&mut self, goal: u64) -> bool {
        // the gather goal's resource is wood
        let gather = self.mv(EE_UNITS_CLS_MV_GATHER_GOAL, 0, goal, 0).0 as u64;
        if gather == 0 {
            return false;
        }
        let resource = self.mv(EE_UNITS_CLS_MV_GATHER_RESOURCE, 0, gather, 0).0 as u64;
        resource != 0 && self.mv(EE_UNITS_CLS_MV_RESOURCE_IS_WOOD, 0, resource, 0).0 != 0
    }
    fn ignore_target(&mut self, unit: u64, target: u64) {
        self.mv(EE_UNITS_CLS_MV_IGNORE_TARGET, unit, target, 0);
    }
    fn melee_retarget(&mut self, unit: u64, target: u64, attack: u64) -> bool {
        // units round 19 (was the C++ case over EEFOFindNewTargetInMeleeRange): `EEFindNewTarget(the melee screen of
        // (unit, target), attack, unit, its tile, 1, target && target's class mIsWall, 1)`
        use crate::units::uu_search::{game::find_new_target_screened, TargetScreen};
        let range = crate::combat::cg_query::cgq_hit_distance_squared(unit, target, -10000.0, -10000.0);
        let (x, y) = tile_of(unit);
        let wall = target != 0
            && crate::units::host_fwd::with_unit_and_class(target, |_, _, cls| cls.is_some_and(|c| c.fields.mIsWall))
                .unwrap_or(false);
        find_new_target_screened(&TargetScreen::Melee { unit, range }, attack, unit, x, y, 1, u8::from(wall), 1) != 0
    }
    fn set_blocking_unit(&mut self, unit: u64, blocker: u64) {
        self.mv(EE_UNITS_CLS_MV_SET_BLOCKING, unit, blocker, 0);
    }
    fn drop_path(&mut self, unit: u64) {
        self.mv(crate::units::cls_host::EE_UNITS_CLS_DROP_PATH, unit, 0, 0);
    }
    fn add_waypoint(&mut self, unit: u64, p: Ge3DPoint, snap: bool) {
        self.mv_p(EE_UNITS_CLS_MV_ADD_WAYPOINT, unit, 0, i64::from(snap), p);
    }
    fn waypoints(&mut self, unit: u64) -> i32 {
        self.mv(crate::units::cls_host::EE_UNITS_CLS_WAYPOINTS, unit, 0, 0).0 as i32
    }
    fn waypoint(&mut self, unit: u64, index: i32) -> Ge3DPoint {
        point(self.mv(EE_UNITS_CLS_MV_WAYPOINT, unit, 0, i64::from(index)).1.p)
    }
    fn second_waypoint(&mut self, unit: u64) -> Option<Ge3DPoint> {
        let (r, io) = self.mv(EE_UNITS_CLS_MV_SECOND_WAYPOINT, unit, 0, 0);
        (r == 0).then_some(point(io.p))
    }
    fn next_waypoint(&mut self, unit: u64) {
        self.mv(EE_UNITS_CLS_MV_NEXT_WAYPOINT, unit, 0, 0);
    }
    fn next_waypoint_point(&mut self, unit: u64) -> Ge3DPoint {
        point(self.mv(crate::units::cls_host::EE_UNITS_CLS_NEXT_WAYPOINT, unit, 0, 0).1.p)
    }
    fn queue_goals(&mut self, unit: u64) -> i32 {
        self.mv(crate::units::cls_host::EE_UNITS_CLS_QUEUE_GOALS, unit, 0, 0).0 as i32
    }
    fn distance_squared_3d(&mut self, unit: u64, p: Ge3DPoint) -> f32 {
        self.mv_p(EE_UNITS_CLS_MV_DISTANCE_3D, unit, 0, 0, p).1.f
    }
    fn clear_bounded_tiles(&mut self, unit: u64) {
        self.mv(EE_UNITS_CLS_MV_BOUNDED, unit, 0, 0);
    }
    fn push_bounded_tile(&mut self, unit: u64, tile: Tile) {
        let mut io = EeUnitsClsIo { a: tile[0] as i64, b: tile[1] as i64, ..Default::default() };
        self.call(EE_UNITS_CLS_MV_PUSH_BOUNDED, unit, 0, 0, 0, &mut io);
    }
    fn find_bounded_path(&mut self, unit: u64, kind: i32, to: Tile) -> Vec<Ge3DPoint> {
        // FindBoundedPath(unit, the map, kind, its tile, to, path, 50) (pm_entry.rs, its PMRQ record)
        let from = tile_of(unit);
        let map = crate::units::host_fwd::world_map();
        // SAFETY: as above
        let (_, path) = {
            crate::astar::pm_entry::find_bounded_path(
                unit,
                map,
                kind,
                (from.0 as i32, from.1 as i32),
                (to[0], to[1]),
                50,
            )
        };
        path.iter().map(|p| Ge3DPoint { x: p.x, y: p.y, z: p.z }).collect()
    }
    fn merge_waypoints(&mut self, unit: u64, path: &mut Vec<Ge3DPoint>) {
        // EEPathManager::MergeWaypoints(path, the unit's waypoints) (waypoints.rs)
        let mut p: Vec<[f32; 3]> = path.iter().map(|q| [q.x, q.y, q.z]).collect();
        if let Some(locs) = crate::units::waypoints::with_list(unit, |l| l.locations()) {
            crate::units::waypoints::merge(&mut p, &locs);
        }
        *path = p.iter().map(|q| Ge3DPoint { x: q[0], y: q[1], z: q[2] }).collect();
    }
    fn set_velocity(&mut self, unit: u64, v: f32) {
        let mut io = EeUnitsClsIo { f: v, ..Default::default() };
        self.call(EE_UNITS_CLS_MV_SET_VELOCITY, unit, 0, 0, 0, &mut io);
    }
    fn start_action(&mut self, unit: u64, action: i32) {
        self.mv(EE_UNITS_CLS_MV_START_ACTION, unit, 0, i64::from(action));
    }
    fn action_changed(&mut self, class: u64, unit: u64) {
        self.mv(EE_UNITS_CLS_MV_ACTION_CHANGED, unit, class, 0);
    }
    fn update_water_state(&mut self, unit: u64) {
        self.mv(EE_UNITS_CLS_MV_UPDATE_WATER_STATE, unit, 0, 0);
    }
    fn cancel_paths(&mut self, unit: u64) {
        crate::units::waypoints::cancel_paths(unit);
    }
    fn set_initial_contact_location(&mut self, unit: u64, p: Ge3DPoint) {
        if self.mv_p(EE_UNITS_CLS_MV_CONTACT_DIFFERS, unit, 0, 0, p).0 != 0 {
            self.mv_p(EE_UNITS_CLS_MV_INITIAL_CONTACT, unit, 0, 0, p);
        }
    }
    fn request_path(&mut self, unit: u64, goal: u64, to: Tile, revs: i32, graph: bool, arg8: bool) {
        // `PathToGoal`'s request: an enemy avoidance modifier for a unit its player keeps from enemies, the goal's
        // attempt counted, `RequestUnitPath(unit, its tile, to, false, revs, graph, modifier, arg8)`
        use crate::astar::modifier_obj::{handle_of, new_enemy_avoidance};
        let avoids = self.mv(EE_UNITS_CLS_MV_AVOIDS_ENEMIES, unit, 0, 0).0 != 0;
        let modifier = avoids.then(|| new_enemy_avoidance(player_of(unit) as u32));
        self.add_path_attempts(goal, 1);
        let from = tile_of(unit);
        crate::astar::pm::call(crate::astar::pm::PathCall::RequestUnitPath {
            unit,
            from: (from.0 as i32, from.1 as i32),
            to: (to[0], to[1]),
            unlimited: false,
            revs: i64::from(revs),
            graph,
            modifier: handle_of(modifier.as_ref()),
            arg8,
        });
        drop(modifier);
    }
    fn flee_goal(&mut self, unit: u64, to: [f32; 2], keep: bool) {
        self.mv_p(EE_UNITS_CLS_MV_FLEE_GOAL, unit, 0, i64::from(keep), Ge3DPoint { x: to[0], y: to[1], z: 0.0 });
    }
}

fn game() -> ClsGame {
    ClsGame(Game)
}

/// `EEUnitClass::FindPath(unit)`.
pub fn ee_units_mv_find_path(class: u64, unit: u64) {
    mv::find_path(&mut game(), class, unit);
}

/// `EEUnitClass::NextWaypoint(unit)`.
pub fn ee_units_mv_next_waypoint(class: u64, unit: u64) {
    mv::next_waypoint(&mut game(), class, unit);
}

/// `EEUnitClass::BaseHasArrived(unit, value)`.
pub fn ee_units_mv_has_arrived(class: u64, unit: u64, value: f32) -> u8 {
    u8::from(mv::base_has_arrived(&mut game(), class, unit, value))
}

/// `EEUnitClass::AddWaypointAt(unit, x, y, z, snap)`.
pub fn ee_units_mv_add_waypoint_at(unit: u64, x: f32, y: f32, z: f32, snap: u8) {
    mv::add_waypoint_at(&mut game(), unit, x, y, z, snap != 0);
}

/// `EEUnitClass::PathToward(unit, from, to, snap)` (the points' x, y, z).
#[allow(clippy::too_many_arguments)] // the two points' coordinates
pub fn ee_units_mv_path_toward(unit: u64, fx: f32, fy: f32, fz: f32, tx: f32, ty: f32, tz: f32, snap: u8) {
    let (from, to) = (Ge3DPoint { x: fx, y: fy, z: fz }, Ge3DPoint { x: tx, y: ty, z: tz });
    mv::path_toward(&mut game(), unit, from, to, snap != 0);
}

/// `EEUnitClass::PathToGoal(unit)`.
pub fn ee_units_mv_path_to_goal(class: u64, unit: u64) {
    mv::path_to_goal(&mut game(), class, unit);
}

/// `EEUnitClass::Flee(unit)`.
pub fn ee_units_mv_flee(class: u64, unit: u64) {
    mv::flee(&mut game(), class, unit);
}

/// `EEUnitClass::FleeAttacker(unit)`.
pub fn ee_units_mv_flee_attacker(class: u64, unit: u64) {
    mv::flee_attacker(&mut game(), class, unit);
}
