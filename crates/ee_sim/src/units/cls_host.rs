//! The unit class bodies' host in the game (R5b.4, the thirty-third round): [`TrHost`] over the unit utilities'
//! world reads ([`crate::uu_host::Game`]) and one C++ switch for the rest (`ee_units_cls_host`,
//! EEUnitClassTransports.cpp), and the entry points the C++ dispatchers and members call. Vectors cross as their
//! C++ objects (read and refilled through the unit utilities' host), tiles as `U2DPoint<long>`s (`[c_long; 2]`),
//! units and classes as their objects' addresses. Absent from a test binary.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 on LP64: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;

use ee_base::math::types::{Ge3DPoint, GeTransformation};

use crate::units::cls_air::{self as air, AirHost, ConditionHost, FlightHost};
use crate::units::cls_building::{self as bld, BuildingHost};
use crate::units::cls_transport::{self as tr, Cls, TrHost};
use crate::units::unit_class_fields::EeUnitsUnitClassFields;
use crate::units::uu::{EeUnitsUuUnit, UuHost};
use crate::units::uu_host::Game;
use crate::units::uu_tiles::Tile;

/// One host operation's values.
#[derive(Clone, Debug, Default)]
pub struct EeUnitsClsIo {
    /// a tile or two values in and out
    pub a: i64,
    pub b: i64,
    pub f: f32,
    /// a point's x, y, z
    pub p: [f32; 3],
    /// a second point
    pub q: [f32; 3],
    /// Owned query results, either tile coordinates or [region id, 0].
    pub list: Vec<Tile>,
}

/// The waypoint operations (the paths lane's round 1: the list and its bodies are Rust, waypoints.rs); `a` the unit.
fn waypoint_op(op: i32, a: u64, c: i64, io: &mut EeUnitsClsIo) -> Option<i64> {
    use crate::units::cls_move_host::{
        EE_UNITS_CLS_MV_ADD_WAYPOINT, EE_UNITS_CLS_MV_NEXT_WAYPOINT, EE_UNITS_CLS_MV_SECOND_WAYPOINT,
        EE_UNITS_CLS_MV_WAYPOINT,
    };
    use crate::units::waypoints;
    // SAFETY (each arm): the operation's unit `a` is a live complex unit
    Some(match op {
        EE_UNITS_CLS_WAYPOINTS => waypoints::with_list(a, |l| l.len()).unwrap_or(0) as i64,
        EE_UNITS_CLS_NEXT_WAYPOINT => {
            // GetNextWaypointPoint into a zero point
            waypoints::with_list(a, |l| {
                io.p = l.front().map_or([0.0; 3], |w| w.location);
                if l.is_empty() {
                    waypoints::EE_UNITS_WAYPOINTS_NONE as i64
                } else {
                    0
                }
            })
            .unwrap_or(waypoints::EE_UNITS_WAYPOINTS_NONE as i64)
        }
        EE_UNITS_CLS_DROP_PATH => {
            waypoints::drop_path_safe(a);
            0
        }
        EE_UNITS_CLS_MV_ADD_WAYPOINT => {
            waypoints::add(a, io.p, c != 0);
            0
        }
        EE_UNITS_CLS_MV_WAYPOINT => {
            waypoints::with_list(a, |l| {
                io.p = l.get(c as usize).expect("a waypoint index").location;
            });
            0
        }
        EE_UNITS_CLS_MV_SECOND_WAYPOINT => match waypoints::with_list(a, |l| l.second()).flatten() {
            Some(p) => {
                io.p = p;
                0
            }
            None => waypoints::EE_UNITS_WAYPOINTS_NONE as i64,
        },
        EE_UNITS_CLS_MV_NEXT_WAYPOINT => {
            waypoints::next_safe(a);
            0
        }
        _ => return None,
    })
}

// ---- the host operations (`ee_units_cls_host`'s `op`)
/// `gContinentManager.IsNextToArea(c, d, a)`
pub const EE_UNITS_CLS_NEXT_TO_AREA: i32 = 1;
/// continent `a`'s `GetShoreInRegion(b, list, c)`
pub const EE_UNITS_CLS_SHORE_IN_REGION: i32 = 2;
/// continent `a`'s `GetShoreNextTo(b, list)`
pub const EE_UNITS_CLS_SHORE_NEXT_TO: i32 = 3;
/// `gContinentManager.GetAdjacentIDs(list, b)` (each id pushed as a pair's x)
pub const EE_UNITS_CLS_ADJACENT_IDS: i32 = 4;
/// unit `a`'s `SetLocation(io.p, false)`
pub const EE_UNITS_CLS_SET_LOCATION: i32 = 10;
/// unit `a`'s `mCargo[c]`
pub const EE_UNITS_CLS_CARGO: i32 = 13;
/// unit `a`'s `mContainer`
pub const EE_UNITS_CLS_CONTAINER: i32 = 14;
/// unit `a`'s `mWaypoints.size()`
pub const EE_UNITS_CLS_WAYPOINTS: i32 = 15;
/// unit `a`'s `GetNextWaypointPoint(io.p)` (its answer: 0 when there is one)
pub const EE_UNITS_CLS_NEXT_WAYPOINT: i32 = 16;
/// unit `a`'s `GetQueueGoals(c).size()`
pub const EE_UNITS_CLS_QUEUE_GOALS: i32 = 17;
/// unit `a`'s `mStats->GetMaxVelocity()` into `io.p[0]`, `GetMaxAngularVelocity()` into `io.p[1]`
pub const EE_UNITS_CLS_TURN_SPEEDS: i32 = 18;
/// unit `a`'s `mHomeBase`
pub const EE_UNITS_CLS_HOME_BASE: i32 = 20;
/// unit `a`'s `DropPath()`
pub const EE_UNITS_CLS_DROP_PATH: i32 = 22;
/// `gWorld.mMap->mTerrainMesh.GetIsSpaceMap()`
pub const EE_UNITS_CLS_IS_SPACE_MAP: i32 = 27;
/// `gWorld.mMap->mSize`
pub const EE_UNITS_CLS_MAP_SIZE: i32 = 28;
/// unit `a`'s command's type (0: none)
pub const EE_UNITS_CLS_COMMAND_TYPE: i32 = 31;
/// class `b`'s `mProjectileClass`' `mCategory` (-1: none)
pub const EE_UNITS_CLS_PROJECTILE_CATEGORY: i32 = 35;
/// `EEGoalHasLocation(unit a's goal)`
pub const EE_UNITS_CLS_GOAL_HAS_LOCATION: i32 = 37;

/// The class bodies' host's plain reads over the world views (the units' behaviour lane, round 2; they were
/// EEUnitClassTransports.cpp `ee_units_cls_host`'s cases): the unit `a`'s cargo, container, command, home base and
/// stats' turn speeds, the class `b`'s projectile's category, the map's size; None for the C++ host's.
fn cls_view(op: i32, a: u64, b: u64, c: i64, d: i64, io: &mut EeUnitsClsIo) -> Option<i64> {
    if let Some(v) = waypoint_op(op, a, c, io) {
        return Some(v);
    }
    if let Some(v) = crate::units::cls_mv_view::cls_mv_view(op, a, b, c, d, io) {
        return Some(v);
    }
    if !matches!(
        op,
        EE_UNITS_CLS_MAP_SIZE
            | EE_UNITS_CLS_PROJECTILE_CATEGORY
            | EE_UNITS_CLS_CARGO
            | EE_UNITS_CLS_CONTAINER
            | EE_UNITS_CLS_HOME_BASE
            | EE_UNITS_CLS_COMMAND_TYPE
            | EE_UNITS_CLS_TURN_SPEEDS
    ) {
        return None;
    }
    crate::world::game_hooks::with_world(|world| {
        match op {
            EE_UNITS_CLS_MAP_SIZE => return Some(world.map()?.rts.mSize as i64),
            EE_UNITS_CLS_PROJECTILE_CATEGORY => {
                let class = world.unit_classes().by_handle(b)?;
                let projectile = class.links.mProjectileClass.and_then(|id| world.class(id));
                return Some(projectile.map_or(-1, |p| p.fields.mCategory as i64));
            }
            _ => {}
        }
        let u = crate::world::UnitView::from_world_handle(world, a)?;
        if !u.is_complex() {
            return None;
        }
        let units = world.units();
        Some(match op {
            EE_UNITS_CLS_CARGO => units.handle_of_opt(*u.complex_fields().mCargo.get(usize::try_from(c).ok()?)?) as i64,
            EE_UNITS_CLS_CONTAINER => units.handle_of_opt(u.complex_fields().mContainer) as i64,
            EE_UNITS_CLS_HOME_BASE => units.handle_of_opt(u.complex_fields().mHomeBase) as i64,
            EE_UNITS_CLS_COMMAND_TYPE => i64::from(u.command_type()),
            _ => {
                let s = &u.stats()?.upgrade().fields;
                io.p[0] = s.mMaxVelocity;
                io.p[1] = s.mMaxAngularVelocity;
                0
            }
        })
    })
}

// ---- round 9's statements (3400..3449)
/// `p = gWorld.mMap->GetTileLocation(c, d)` (untouched when there is no tile)
pub const EE_UNITS_CLS_R_TILE_LOCATION: i32 = 3400;
/// `EELoadTransportGoalCast(unit->GetGoal())`
pub const EE_UNITS_CLS_R_LOAD_GOAL: i32 = 3401;
/// goal `b`'s `GetLoadUnitTile()` (x, y << 32)
pub const EE_UNITS_CLS_R_LOAD_GOAL_TILE: i32 = 3402;
/// `EEAttackUnitCast(unit->GetGoal())`
pub const EE_UNITS_CLS_R_ATTACK_GOAL: i32 = 3403;
/// goal `b`'s `GetAttackTarget()`
pub const EE_UNITS_CLS_R_ATTACK_TARGET_OF: i32 = 3404;
/// unit `b`'s `mHitPoints`
pub const EE_UNITS_CLS_R_HIT_POINTS_OF: i32 = 3405;
/// `unit->mPlayer->mAirTraffic[unit->GetUnitClass()->mAirTrafficType - 1]`
pub const EE_UNITS_CLS_R_ATC: i32 = 3406;
/// continent `b`'s `GetHullCenter()` (x, y << 32)
pub const EE_UNITS_CLS_R_HULL_CENTER: i32 = 3407;
/// `p = ` goal `b`'s `GetGroundTarget()`
pub const EE_UNITS_CLS_R_GROUND_TARGET: i32 = 3408;
/// unit `b`'s `mComplexUnit`
pub const EE_UNITS_CLS_R_COMPLEX_OF: i32 = 3409;
/// `p = ` complex unit `b`'s location
pub const EE_UNITS_CLS_R_LOCATION_OF: i32 = 3410;
/// `p = ` unit `b`'s tile centre and its tile's height
pub const EE_UNITS_CLS_R_TILE_CENTER_OF: i32 = 3411;
/// goal `b`'s `GetPatrolTarget()`
pub const EE_UNITS_CLS_R_PATROL_TARGET: i32 = 3412;
/// goal `b`'s `GetExploreTileCenter(p)`
pub const EE_UNITS_CLS_R_EXPLORE_CENTER: i32 = 3413;
/// `unit->SetGoal(goal b, c, 0)`
pub const EE_UNITS_CLS_R_SET_GOAL_KEEP: i32 = 3414;

const GOAL_LOCATION: i64 = 1;
const GOAL_ATTACK_UNIT: i64 = 2;
const GOAL_ATTACK_GROUND: i64 = 3;
const GOAL_PATROL: i64 = 9;
const GOAL_EXPLORE: i64 = 10;

/// One of the air classes' bodies (uca_air.rs's `run_uca`, as the C++ member called it).
pub(crate) fn uca_call(what: i32, class: u64, unit: u64, _a: u64, p: &mut [f32; 4]) {
    #[cfg(not(test))]
    {
        let mut f = [p[0], p[1], p[2]];
        crate::units::uca_air::game::run_uca(what, (class, unit), &mut f);
        p[..3].copy_from_slice(&f);
    }
    #[cfg(test)]
    let _ = (what, class, unit, p);
}

/// The game's world for the class bodies.
pub struct ClsGame(pub Game);

/// The naval building's `HasSunk` (the dock): the trigger's sunk test ([`cond::sunk`]) over the same statements.
pub(crate) fn has_sunk(unit: u64) -> bool {
    cond::sunk(&mut ClsGame(Game), unit)
}

impl ClsGame {
    pub(crate) fn call(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64, io: &mut EeUnitsClsIo) -> i64 {
        // SAFETY: the class bodies hand over live objects (cls_fwd_view.rs: the members' Rust bodies)
        if let Some(v) = crate::units::cls_fwd_view::cls_fwd(op, a, b, c, d, io) {
            return v;
        }
        if let Some(v) = cls_view(op, a, b, c, d, io) {
            return v;
        }
        #[cfg(not(test))]
        if let Some(v) = crate::units::uc_host_fwd::cls(op, a, b, c, d, io) {
            return v;
        }
        0
    }
    fn list(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64, ab: Tile) -> Vec<Tile> {
        let mut io = EeUnitsClsIo { a: ab[0] as i64, b: ab[1] as i64, ..Default::default() };
        self.call(op, a, b, c, d, &mut io);
        io.list
    }
}

impl TrHost for ClsGame {
    fn unit(&mut self, obj: u64) -> tr::TrUnit {
        crate::units::host_fwd::with_unit_and_class(obj, |world, u, cls| tr::TrUnit {
            uu: crate::units::uu::unit_record(world, obj),
            tile: [u.rts.mTileX, u.rts.mTileY],
            class: cls.map(|c| c.fields).unwrap_or_default(),
            cx: u.complex.clone(),
        })
        .unwrap_or_default()
    }
    fn class(&mut self, class: u64) -> EeUnitsUnitClassFields {
        class_fields(class)
    }
    fn map_tile(&mut self, x: i32, y: i32) -> u64 {
        let map = self.0.map();
        self.0.map_tile(map, x, y)
    }
    fn tile_terrain(&mut self, tile: u64) -> i32 {
        self.0.tile_terrain(tile)
    }
    fn is_edge_tile(&mut self, x: i32, y: i32) -> bool {
        self.0.is_edge_tile(x, y)
    }
    fn tile_visible_to(&mut self, tile: u64, player: u64) -> bool {
        self.0.tile_visible_to(tile, player)
    }
    fn tile_location(&mut self, x: i32, y: i32) -> Ge3DPoint {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_R_TILE_LOCATION, 0, 0, x as i64, y as i64, &mut io);
        Ge3DPoint { x: io.p[0], y: io.p[1], z: io.p[2] }
    }
    fn continent_id(&mut self, x: i32, y: i32) -> u16 {
        self.0.continent_id(x, y)
    }
    fn continent_at(&mut self, x: i32, y: i32) -> u64 {
        self.0.continent_at(x, y)
    }
    fn continent_number(&mut self, continent: u64) -> u16 {
        self.0.continent_number(continent)
    }
    fn continent_category(&mut self, continent: u64) -> u8 {
        self.0.continent_category(continent)
    }
    fn continent_by_id(&mut self, id: u16) -> u64 {
        self.0.continent_by_id(id)
    }
    fn continent_of(&mut self, x: i32, y: i32, kind: i32) -> u16 {
        self.0.continent_of(x, y, kind)
    }
    fn continent_link(&mut self, row: u16, column: u16) -> bool {
        self.0.continent_link(row, column)
    }
    fn next_to_area(&mut self, x: i32, y: i32, id: u16) -> bool {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_NEXT_TO_AREA, u64::from(id), 0, x as i64, y as i64, &mut io) != 0
    }
    fn adjacent_ids(&mut self, id: u16) -> Vec<u16> {
        self.list(EE_UNITS_CLS_ADJACENT_IDS, 0, u64::from(id), 0, 0, [0, 0]).iter().map(|t| t[0] as u16).collect()
    }
    fn shore_in_region(&mut self, continent: u64, id: u16, kind: i32) -> Vec<Tile> {
        self.list(EE_UNITS_CLS_SHORE_IN_REGION, continent, u64::from(id), kind as i64, 0, [0, 0])
    }
    fn shore_next_to(&mut self, continent: u64, id: u16) -> Vec<Tile> {
        self.list(EE_UNITS_CLS_SHORE_NEXT_TO, continent, u64::from(id), 0, 0, [0, 0])
    }
    fn blocked(&mut self, player: u64, unit_type: u32, tile: u64) -> bool {
        // EEGetBlockingUnits' answer (ee_units_uu_tile_units_standing's, its note included)
        crate::units::uu_ffi::tile_units_standing(player, unit_type as i32, tile, false, 2).0
    }
    fn line_blocked(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) -> bool {
        self.0.line_blocked(x1, y1, x2, y2)
    }
    fn tile_line(&mut self, from: Tile, to: Tile) -> Vec<Tile> {
        self.0.tile_line(from[0], from[1], to[0], to[1], true, false)
    }
    fn tiles_in_radius(&mut self, at: Tile) -> Vec<Tile> {
        let mut tiles = Vec::new();
        crate::units::uu_ffi::tiles_in_radius(at[0], at[1], 2, true, &mut tiles);
        tiles
    }
    fn line_tiles(&mut self, from: Tile, to: Tile) -> Vec<Tile> {
        // `U2DPoint(from).GetLineTiles(U2DPoint(to), 1.0f, list)` (ee_base u2d.rs)
        let (from, to) = ([from[0] as i32, from[1] as i32], [to[0] as i32, to[1] as i32]);
        ee_base::math::u2d::line_tiles(from, to, 1.0).iter().map(|t| [t[0] as i32, t[1] as i32]).collect()
    }
    fn path_length(&mut self, unit: u64, tile: &mut Tile, walls: bool) -> f32 {
        // EEGetPathLengthTo(unit, tile, 0x10, walls) (its note included)
        let mut at = [tile[0], tile[1]];
        let length = crate::units::uu_ffi::path_length_to(unit, &mut at, 0x10, walls);
        *tile = [at[0], at[1]];
        length
    }
    fn set_location(&mut self, unit: u64, point: Ge3DPoint) {
        let mut io = EeUnitsClsIo { p: [point.x, point.y, point.z], ..Default::default() };
        self.call(EE_UNITS_CLS_SET_LOCATION, unit, 0, 0, 0, &mut io);
    }
    fn surrounding_tiles(&mut self, unit: u64) -> Vec<Tile> {
        // `unit->mUnitClass->GetSurroundingTiles(unit, tiles, 0, false)` (units round 21: was the host's)
        let class = crate::units::rec::unit_class_handle(unit);
        crate::units::uu_host::surrounding_tiles_of(class, unit, 0)
    }
    fn load_goal_tile(&mut self, unit: u64) -> Option<Tile> {
        let mut io = EeUnitsClsIo::default();
        let goal = self.call(EE_UNITS_CLS_R_LOAD_GOAL, unit, 0, 0, 0, &mut io) as u64;
        if goal == 0 {
            return None;
        }
        let tile = self.call(EE_UNITS_CLS_R_LOAD_GOAL_TILE, unit, goal, 0, 0, &mut io);
        Some([tile as i32, (tile >> 32) as i32])
    }
    fn cargo(&mut self, unit: u64, index: i32) -> u64 {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_CARGO, unit, 0, index as i64, 0, &mut io) as u64
    }
    fn container(&mut self, unit: u64) -> u64 {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_CONTAINER, unit, 0, 0, 0, &mut io) as u64
    }
    fn waypoints(&mut self, unit: u64) -> i32 {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_WAYPOINTS, unit, 0, 0, 0, &mut io) as i32
    }
    fn next_waypoint(&mut self, unit: u64) -> Ge3DPoint {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_NEXT_WAYPOINT, unit, 0, 0, 0, &mut io);
        Ge3DPoint { x: io.p[0], y: io.p[1], z: io.p[2] }
    }
    fn queue_goals(&mut self, unit: u64, index: i32) -> i32 {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_QUEUE_GOALS, unit, 0, index as i64, 0, &mut io) as i32
    }
    fn goal_kind(&mut self, unit: u64) -> i32 {
        self.0.goal_kind(unit)
    }
}

impl AirHost for ClsGame {
    fn plain(&mut self, obj: u64) -> air::Plain {
        crate::units::host_fwd::with_unit_and_class(obj, |w, u, cls| {
            let mut p = air::Plain {
                tile: crate::units::rec::tile_handle_in(w, u.rts.mTile),
                velocity: u.complex.mVelocity,
                arrived: u.complex.mHasArrived,
                ammunition: u.complex.mAmmunition as u32,
                flight_time: u.complex.mFlightTime,
                clearance: u.complex.mIsClearanceGranted,
                hit_points: u.unit.mHitPoints,
                ..Default::default()
            };
            if let Some(c) = cls {
                p.domains = c.fields.mDomains;
                p.traffic = c.fields.mAirTrafficType as i32;
                p.category = c.fields.mCategory;
            }
            p
        })
        .unwrap_or_default()
    }
    fn physics_order(&mut self, unit: u64) -> u32 {
        crate::units::rec::with_unit(unit, |u| u.complex.mCurrentPhysicsOrder).unwrap_or(0)
    }
    fn unit_type(&mut self, unit: u64) -> u32 {
        crate::units::host_fwd::with_unit_and_class(unit, |_, _, cls| cls.map(|c| c.fields.mUnitType))
            .flatten()
            .unwrap_or(0)
    }
    fn location(&mut self, unit: u64) -> GeTransformation {
        self.0.location(unit)
    }
    fn turn_speeds(&mut self, unit: u64) -> (f32, f32) {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_TURN_SPEEDS, unit, 0, 0, 0, &mut io);
        (io.p[0], io.p[1])
    }
    fn map_tile(&mut self, x: i32, y: i32) -> u64 {
        let map = self.0.map();
        self.0.map_tile(map, x, y)
    }
    fn tile_height(&mut self, tile: u64) -> f32 {
        self.0.tile_height(tile)
    }
    fn mesh_z(&mut self, x: i32, y: i32) -> f32 {
        let map = self.0.map();
        self.0.mesh_z(map, x, y)
    }
    fn tile_line(&mut self, from: Tile, to: Tile) -> Vec<Tile> {
        self.0.tile_line(from[0], from[1], to[0], to[1], true, false)
    }
    fn tiles_near_point(&mut self, point: Ge3DPoint, distance: f32) -> Vec<Tile> {
        let mut tiles = Vec::new();
        crate::units::uu_ffi::tiles_near_point([point.x, point.y, point.z], distance, &mut tiles);
        tiles
    }
}

impl ClsGame {
    fn point_op(&mut self, op: i32, unit: u64, class: u64, flag: i64, p: Ge3DPoint, q: Ge3DPoint) -> i64 {
        let mut io = EeUnitsClsIo { p: [p.x, p.y, p.z], q: [q.x, q.y, q.z], ..Default::default() };
        self.call(op, unit, class, flag, 0, &mut io)
    }
}

impl FlightHost for ClsGame {
    fn home_base(&mut self, unit: u64) -> u64 {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_HOME_BASE, unit, 0, 0, 0, &mut io) as u64
    }
    fn waypoints(&mut self, unit: u64) -> i32 {
        TrHost::waypoints(self, unit)
    }
    fn next_waypoint(&mut self, unit: u64) -> Ge3DPoint {
        TrHost::next_waypoint(self, unit)
    }
    fn flight_target(&mut self, unit: u64) -> Option<Ge3DPoint> {
        // GetNextFlightState's goal target (0x615ccf): the goal's ground target, its attack target's point (its
        // tile's centre and height for a simple unit), its patrol target's point or its explore tile's centre
        let mut io = EeUnitsClsIo::default();
        let goal = self.call(crate::units::cls_move_host::EE_UNITS_CLS_MV_GOAL, unit, 0, 0, 0, &mut io) as u64;
        if goal == 0 {
            return None;
        }
        match self.call(crate::units::cls_move_host::EE_UNITS_CLS_MV_GOAL_KIND, unit, goal, 0, 0, &mut io) {
            GOAL_LOCATION | GOAL_ATTACK_GROUND => {
                self.call(EE_UNITS_CLS_R_GROUND_TARGET, unit, goal, 0, 0, &mut io);
            }
            GOAL_ATTACK_UNIT => {
                let other = self.call(EE_UNITS_CLS_R_ATTACK_TARGET_OF, unit, goal, 0, 0, &mut io) as u64;
                if other == 0 {
                    return None;
                }
                let complex = self.call(EE_UNITS_CLS_R_COMPLEX_OF, unit, other, 0, 0, &mut io) as u64;
                if complex != 0 {
                    self.call(EE_UNITS_CLS_R_LOCATION_OF, unit, complex, 0, 0, &mut io);
                } else {
                    self.call(EE_UNITS_CLS_R_TILE_CENTER_OF, unit, other, 0, 0, &mut io);
                }
            }
            GOAL_PATROL => {
                let target = self.call(EE_UNITS_CLS_R_PATROL_TARGET, unit, goal, 0, 0, &mut io) as u64;
                self.call(EE_UNITS_CLS_R_LOCATION_OF, unit, target, 0, 0, &mut io);
            }
            GOAL_EXPLORE => {
                self.call(EE_UNITS_CLS_R_EXPLORE_CENTER, unit, goal, 0, 0, &mut io);
            }
            _ => return None,
        }
        Some(Ge3DPoint { x: io.p[0], y: io.p[1], z: io.p[2] })
    }
    fn drop_path(&mut self, unit: u64) {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_DROP_PATH, unit, 0, 0, 0, &mut io);
    }
    fn add_waypoint(&mut self, _class: u64, unit: u64, point: Ge3DPoint, snap: bool) {
        crate::units::cls_move_host::ee_units_mv_add_waypoint_at(unit, point.x, point.y, point.z, u8::from(snap));
    }
    fn path_toward(&mut self, _class: u64, unit: u64, from: Ge3DPoint, to: Ge3DPoint, snap: bool) {
        // PathToward's one call
        crate::units::cls_move_host::ee_units_mv_path_toward(
            unit,
            from.x,
            from.y,
            from.z,
            to.x,
            to.y,
            to.z,
            u8::from(snap),
        );
    }
    fn fly_to_goal(&mut self, class: u64, point: Ge3DPoint, unit: u64) {
        // FlyToGoal's one call (uca_air.rs)
        let mut p = [point.x, point.y, point.z, 0.0];
        uca_call(crate::units::uca_air::EE_UNITS_UCA_DO_FLY_TO_GOAL, class, unit, 0, &mut p);
    }
    fn runway_goal(&mut self, unit: u64, point: Ge3DPoint) {
        // ApproachRunway's move goal (0x615f7d): kept behind an exploration, else the only goal
        let goal = self.point_op(
            crate::units::cls_carrier_host::EE_UNITS_CLS_CR_DECK_GOAL,
            unit,
            0,
            0,
            point,
            Ge3DPoint::default(),
        );
        let mut io = EeUnitsClsIo::default();
        let state = self.call(crate::units::cls_move_host::EE_UNITS_CLS_MV_GOAL, unit, 0, 0, 0, &mut io) as u64;
        let keep = state != 0
            && self.call(crate::units::cls_move_host::EE_UNITS_CLS_MV_GOAL_KIND, unit, state, 0, 0, &mut io)
                == GOAL_EXPLORE;
        if !keep {
            self.call(crate::units::cls_carrier_host::EE_UNITS_CLS_CR_CLEAR_GOAL_QUEUE, unit, 0, 0, 0, &mut io);
        }
        self.call(EE_UNITS_CLS_R_SET_GOAL_KEEP, unit, goal as u64, i64::from(keep), 0, &mut io);
    }
}

impl BuildingHost for ClsGame {
    fn unit(&mut self, obj: u64) -> EeUnitsUuUnit {
        self.0.unit(obj)
    }
    fn gate_unit_info(&mut self, obj: u64) -> (i32, u8, u32, f32) {
        crate::units::host_fwd::with_unit_and_class(obj, |_, u, cls| {
            let c = cls?;
            Some((u.unit.mHitPoints, c.fields.mDomains, c.fields.mUnitType, c.fields.mInnerCollisionSphere))
        })
        .flatten()
        .unwrap_or((0, 0, 0, 0.0))
    }
    fn map_tile(&mut self, x: i32, y: i32) -> u64 {
        let map = self.0.map();
        self.0.map_tile(map, x, y)
    }
    fn tile_terrain(&mut self, tile: u64) -> i32 {
        self.0.tile_terrain(tile)
    }
    fn raised_corners(&mut self, x: i32, y: i32) -> i32 {
        let map = self.0.map();
        self.0.raised_corners(map, x, y)
    }
    fn mesh_z(&mut self, x: i32, y: i32) -> f32 {
        let map = self.0.map();
        self.0.mesh_z(map, x, y)
    }
    fn is_space_map(&mut self) -> bool {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_IS_SPACE_MAP, 0, 0, 0, 0, &mut io) != 0
    }
    fn map_size(&mut self) -> i32 {
        let mut io = EeUnitsClsIo::default();
        self.call(EE_UNITS_CLS_MAP_SIZE, 0, 0, 0, 0, &mut io) as i32
    }
    fn continent_at(&mut self, x: i32, y: i32) -> u64 {
        self.0.continent_at(x, y)
    }
    fn hull_center(&mut self, continent: u64) -> Tile {
        let mut io = EeUnitsClsIo::default();
        let center = self.call(EE_UNITS_CLS_R_HULL_CENTER, 0, continent, 0, 0, &mut io);
        [center as i32, (center >> 32) as i32]
    }
    fn position(&mut self, unit: u64) -> [f32; 3] {
        self.0.position(unit)
    }
    fn units_near(&mut self, point: [f32; 3], radius: f32) -> Vec<u64> {
        // EEGetUnitsNear (ee_units_uu_units_near's units)
        crate::units::uu_ffi::units_near(point, radius)
    }
    fn unit_set_contains(&mut self, unit_type: u32, set: i32) -> bool {
        self.0.unit_set_contains(unit_type, set)
    }
    fn enemy(&mut self, player: u64, other_id: i32) -> bool {
        self.0.enemy(player, other_id)
    }
    fn part(&mut self, complex: u64, next: bool) -> u64 {
        self.0.part(complex, next)
    }
}

impl ClsGame {
    fn ask(&mut self, op: i32, unit: u64, class: u64) -> i64 {
        let mut io = EeUnitsClsIo::default();
        self.call(op, unit, class, 0, 0, &mut io)
    }
}

impl ConditionHost for ClsGame {
    fn command_type(&mut self, unit: u64) -> i32 {
        self.ask(EE_UNITS_CLS_COMMAND_TYPE, unit, 0) as i32
    }
    fn next_flight_point(&mut self, unit: u64) -> Option<Ge3DPoint> {
        let mut io = EeUnitsClsIo::default();
        (self.call(EE_UNITS_CLS_NEXT_WAYPOINT, unit, 0, 0, 0, &mut io) == 0).then_some(Ge3DPoint {
            x: io.p[0],
            y: io.p[1],
            z: io.p[2],
        })
    }
    fn position(&mut self, unit: u64) -> Ge3DPoint {
        let p = self.0.position(unit);
        Ge3DPoint { x: p[0], y: p[1], z: p[2] }
    }
    fn ground_height(&mut self, point: Ge3DPoint) -> f32 {
        // GetGroundHeight's one call (uca_air.rs; the C++ handed its class, which the body does not read)
        let mut p = [point.x, point.y, point.z, 0.0];
        uca_call(crate::units::uca_air::EE_UNITS_UCA_DO_GROUND_HEIGHT, 0, 0, 0, &mut p);
        p[0]
    }
    fn bomb_on_target(&mut self, class: u64, unit: u64) -> bool {
        crate::units::ucn_noted::ee_units_ucn_bomb_on_target(class, unit)
    }
    fn away_from_goal(&mut self, class: u64, unit: u64) -> bool {
        crate::units::ucn_noted::ee_units_ucn_away_from_goal(class, unit)
    }
    fn projectile_category(&mut self, class: u64) -> i32 {
        self.ask(EE_UNITS_CLS_PROJECTILE_CATEGORY, 0, class) as i32
    }
    fn attack_target_alive(&mut self, unit: u64) -> bool {
        let goal = self.ask(EE_UNITS_CLS_R_ATTACK_GOAL, unit, 0) as u64;
        goal != 0 && {
            let target = self.ask(EE_UNITS_CLS_R_ATTACK_TARGET_OF, unit, goal) as u64;
            target != 0 && self.ask(EE_UNITS_CLS_R_HIT_POINTS_OF, unit, target) > 0
        }
    }
    fn goal_has_location(&mut self, unit: u64) -> bool {
        self.ask(EE_UNITS_CLS_GOAL_HAS_LOCATION, unit, 0) != 0
    }
    fn request_queued(&mut self, unit: u64) -> bool {
        // the unit in its air traffic control's landing or take-off queue
        // the control's id crosses the ask's integer answer (`EE_UNITS_CLS_R_ATC`: `to_raw`, 0 none)
        let Some(control) = crate::ids::AtcId::from_raw(self.ask(EE_UNITS_CLS_R_ATC, unit, 0) as u64) else {
            return false;
        };
        let plane = unit as usize as *mut c_void;
        crate::units::atc::host_queue_position(control, plane, 1) >= 0
            || crate::units::atc::host_queue_position(control, plane, 0) >= 0
    }
}

/// The game host and a class object's record.
fn game(class: u64) -> (ClsGame, Cls) {
    let mut h = ClsGame(Game);
    let fields = TrHost::class(&mut h, class);
    (h, Cls(fields))
}

/// A `U2DPoint<long>`.
///
/// `EEUnitClass::CanUnloadAt`.
pub fn ee_units_tr_can_unload_at(class: u64, transport: u64, x: i32, y: i32) -> bool {
    let (mut h, cls) = game(class);
    tr::can_unload_at(&mut h, cls, transport, x, y)
}

/// `EEUnitClass::CanLoad`.
pub fn ee_units_tr_can_load(class: u64, transport: u64, unit: u64) -> bool {
    let (mut h, cls) = game(class);
    tr::can_load(&mut h, cls, transport, unit)
}

/// `EEUnitClass::CanUnloadNear` (`tiles`: the unload, first cargo and destination tiles).
pub fn ee_units_tr_can_unload_near(
    class: u64,
    transport: u64,
    cargo: u64,
    unload: [i32; 2],
    first: [i32; 2],
    destination: [i32; 2],
) -> bool {
    let (mut h, cls) = game(class);
    tr::can_unload_near(&mut h, cls, transport, cargo, unload, first, destination)
}

/// `EEUnitClass::FindRendezvousTiles`.
pub fn ee_units_tr_rendezvous_tiles(
    class: u64,
    units: &[u64],
    transport: u64,
    out_transport: &mut [i32; 2],
    out_unit: &mut [i32; 2],
) {
    let (mut h, cls) = game(class);
    tr::rendezvous_tiles(&mut h, cls, units, transport, out_transport, out_unit);
}

/// `EEUnitClass::FindUnloadTiles`.
pub fn ee_units_tr_unload_tiles(
    class: u64,
    transport: u64,
    destination: [i32; 2],
    out_unload: &mut [i32; 2],
    out_first: &mut [i32; 2],
    out_tile: &mut [i32; 2],
) {
    let (mut h, cls) = game(class);
    let mut out = [*out_unload, *out_first, *out_tile];
    if tr::unload_tiles(&mut h, cls, transport, destination, &mut out) {
        *out_unload = out[0];
        *out_first = out[1];
        *out_tile = out[2];
    }
}

/// `FilterLoadable` over Rust lists.
pub fn tr_filter_loadable_list(class: u64, units: &mut Vec<u64>, transport: u64, rejected: &mut Vec<u64>) {
    let (mut h, cls) = game(class);
    tr::filter_loadable(&mut h, cls, units, transport, rejected);
}

/// `EEUnitClass::HasArrived` of the naval transport.
pub fn ee_units_tr_naval_has_arrived(unit: u64, value: f32) -> bool {
    let mut h = ClsGame(Game);
    tr::naval_has_arrived(&mut h, unit, value)
}

fn class_fields(class: u64) -> EeUnitsUnitClassFields {
    crate::units::host_fwd::class_fields_opt(class).unwrap_or_default()
}

/// `EEUnitClass::GetHeightAt` (`class` the unit's class object).
pub fn ee_units_cls_height_at(class: u64, unit: u64, x: f32, y: f32, z: f32) -> f32 {
    let mut h = ClsGame(Game);
    let fields = class_fields(class);
    air::height_at(&mut h, &fields, unit, Ge3DPoint { x, y, z })
}

/// `EEUnitClass::GetNextFlightState`.
pub fn ee_units_cls_next_flight_state(unit: u64) -> u32 {
    air::next_flight_state(&mut ClsGame(Game), unit)
}

/// `EEUnitClass::ApproachRunway` (`class` the plane's class object).
pub fn ee_units_cls_approach_runway(class: u64, unit: u64, dx: i32, dy: i32) {
    let mut h = ClsGame(Game);
    let fields = class_fields(class);
    air::approach_runway(&mut h, class, &fields, unit, dx, dy);
}

/// `EEUnitClass::TakeOffFromRunway`.
pub fn ee_units_cls_take_off_from_runway(class: u64, unit: u64, dx: i32, dy: i32) {
    let mut h = ClsGame(Game);
    let fields = class_fields(class);
    air::take_off_from_runway(&mut h, class, &fields, unit, dx, dy);
}

/// `EEGetFacingQuarter`.
pub fn ee_units_cls_facing_quarter(x: i32, y: i32) -> i32 {
    bld::facing_quarter(&mut ClsGame(Game), x, y)
}

/// A navy yard's facing at a tile (`GetNavyYardFacing`).
pub fn ee_units_cls_navy_yard_facing(x: u32, y: u32) -> i32 {
    bld::navy_yard_facing(&mut ClsGame(Game), x, y)
}

/// `EEGetDockFacing`.
pub fn ee_units_cls_dock_facing(x: u32, y: u32) -> i32 {
    bld::dock_facing(&mut ClsGame(Game), x, y)
}

/// `EEAreTilesLevel`.
pub fn tiles_level(tiles: &[Tile]) -> bool {
    bld::tiles_level(&mut ClsGame(Game), tiles)
}

/// The gate's `AreEnemiesNear` (`passers` false) or `IsPasserNear`.
pub fn ee_units_cls_gate_near(unit: u64, passers: bool) -> bool {
    let mut h = ClsGame(Game);
    if passers {
        bld::passer_near(&mut h, unit)
    } else {
        bld::enemies_near(&mut h, unit)
    }
}

/// `EEUnitClass::HasArrived` of the landing kinds (`animal`: the air animal's).
pub fn ee_units_cls_landing_has_arrived(class: u64, unit: u64, value: f32, animal: bool) -> bool {
    let mut h = ClsGame(Game);
    let fields = class_fields(class);
    air::landing_has_arrived(&mut h, &fields, unit, value, animal)
}

// ---- the trigger answers (cls_condition.rs) over `ee_units_cls_cond_host` (EEUnitAI.cpp)
use crate::units::cls_condition::{self as cond, Answer, CombatKind, CondHost, EeUnitsCondIo};

/// The trigger host (`ee_units_cls_cond_host`, EEUnitAI.cpp) after the statements that are one Rust call
/// (uai_fwd_view.rs).
pub(crate) fn cond_host(op: i32, a: u64, b: u64, c: i64, d: i64, io: Option<&mut EeUnitsCondIo>) -> i64 {
    crate::units::uai_fwd_view::cond_fwd(op, a, b, c, d, io).unwrap_or(0)
}

/// The trigger host's plain reads of the unit `a` over the world views (the units' behaviour lane, round 2; they
/// were EEUnitAI.cpp `ee_units_cls_cond_host`'s cases): its goals, last attacker, line of sight, cargo count and
/// position; None for the C++ host's.
fn cond_view(op: i32, a: u64, b: u64, c: i64, io: &mut EeUnitsCondIo) -> Option<i64> {
    use crate::units::cls_condition::{
        EE_UNITS_COND_CARGO, EE_UNITS_COND_CRUSADER, EE_UNITS_COND_DISTANCE_TO, EE_UNITS_COND_GOAL,
        EE_UNITS_COND_INITIAL_CONTACT, EE_UNITS_COND_LAST_ATTACKER, EE_UNITS_COND_LINE_OF_SIGHT,
        EE_UNITS_COND_MINE_DEPLETED, EE_UNITS_COND_POSITION, EE_UNITS_COND_TILE,
    };
    use crate::units::cls_condition::{
        EE_UNITS_COND_GOAL_INFO, EE_UNITS_COND_LOCATION_QUEUED, EE_UNITS_COND_QUEUED_GOAL,
        EE_UNITS_COND_SECONDARY_TARGET,
    };
    /// `IsCrusader()`'s unit types (the four crusaders)
    const CRUSADER_TYPES: [u64; 4] = [0x2e6, 0x2e7, 0x2e8, 0x2e9];
    if !matches!(
        op,
        EE_UNITS_COND_GOAL
            | EE_UNITS_COND_LAST_ATTACKER
            | EE_UNITS_COND_LINE_OF_SIGHT
            | EE_UNITS_COND_CARGO
            | EE_UNITS_COND_POSITION
            | EE_UNITS_COND_DISTANCE_TO
            | EE_UNITS_COND_INITIAL_CONTACT
            | EE_UNITS_COND_TILE
            | EE_UNITS_COND_CRUSADER
            | EE_UNITS_COND_GOAL_INFO
            | EE_UNITS_COND_LOCATION_QUEUED
            | EE_UNITS_COND_QUEUED_GOAL
            | EE_UNITS_COND_SECONDARY_TARGET
            | EE_UNITS_COND_MINE_DEPLETED
    ) {
        return None;
    }
    crate::world::game_hooks::with_world(|world| {
        if op == EE_UNITS_COND_GOAL_INFO {
            return Some(cond::Goal::from_world(world, b).flags());
        }
        if matches!(op, EE_UNITS_COND_LOCATION_QUEUED | EE_UNITS_COND_QUEUED_GOAL) {
            let index = if op == EE_UNITS_COND_LOCATION_QUEUED { 0 } else { c as u32 as usize };
            let queue = world.units().get_by_handle(a).and_then(|u| u.owned_goal_queue(index));
            let found = queue.is_some_and(|q| {
                if op == EE_UNITS_COND_LOCATION_QUEUED {
                    q.goals.iter().any(|&id| cond::Goal::from_world(world, id).is_unforced_location())
                } else {
                    q.goals.first().is_some_and(|&id| id != 0)
                }
            });
            return Some(i64::from(found));
        }
        if op == EE_UNITS_COND_SECONDARY_TARGET {
            let goal =
                world.units().get_by_handle(a).and_then(|u| u.complex.mGoalState).and_then(|id| world.goals().get(id));
            let Some(goal) = goal.filter(|goal| goal.kind == crate::combat::goal_dispatch::GOAL_ATTACK_UNIT) else {
                return Some(0);
            };
            let crate::world::GoalKind::AttackUnit(attack) = &goal.state else { return Some(0) };
            return Some(i64::from(world.units().get_by_handle(attack.target).is_some_and(|u| u.unit.mHitPoints > 0)));
        }
        let u = crate::world::UnitView::from_world_handle(world, a)?;
        if !u.is_complex() {
            return None;
        }
        Some(match op {
            EE_UNITS_COND_GOAL => (if c != 0 { u.goal_handle() } else { u.active_goal_handle() }) as i64,
            EE_UNITS_COND_LAST_ATTACKER => world.units().handle_of_opt(u.complex_fields().mLastAttacker) as i64,
            EE_UNITS_COND_LINE_OF_SIGHT => {
                io.f = crate::units::unit_geom::line_of_sight(&u);
                0
            }
            EE_UNITS_COND_CARGO => u.cargo_len() as i64,
            EE_UNITS_COND_DISTANCE_TO => {
                // DistanceSquaredTo(other complex unit)
                let other = crate::world::UnitView::from_world_handle(world, b)?;
                io.f = crate::units::unit_geom::distance_squared_to(&u, &other);
                0
            }
            EE_UNITS_COND_INITIAL_CONTACT => {
                io.p = u.contact_location();
                0
            }
            EE_UNITS_COND_TILE => {
                // mTile->GetHeight() out, mTile->mTerrainType
                let tile = u.tile_in(world)?;
                io.f = tile.height();
                tile.terrain_type()
            }
            EE_UNITS_COND_CRUSADER => i64::from(CRUSADER_TYPES.contains(&u.class_in(world)?.unit_type())),
            EE_UNITS_COND_MINE_DEPLETED => {
                // mMine == NULL || !mMine->mIsValid || mMine->mResourceAmount <= 0
                let mine = u.complex_fields().mMine.and_then(|id| world.units().get(id));
                i64::from(mine.is_none_or(|m| !m.rts.mIsValid || m.unit.mResourceAmount <= 0))
            }
            _ => {
                io.p = u.location();
                0
            }
        })
    })
}

/// The trigger host's goal answers (the units' behaviour lane, round 3: the goals and their queues are Rust objects,
/// goal_obj.rs and goals.rs; they were EEUnitAI.cpp `ee_units_cls_cond_host`'s cases); None for the C++ host's.
fn cond_goal(op: i32, a: u64, b: u64, c: i64) -> Option<i64> {
    use crate::units::cls_condition::{
        EE_UNITS_COND_GOAL_CONDITION, EE_UNITS_COND_GOAL_ELAPSED, EE_UNITS_COND_GOAL_TARGET,
    };
    use crate::units::goal_obj;
    Some(match op {
        EE_UNITS_COND_GOAL_CONDITION => {
            let event = c as u32 as u64;
            i64::from(goal_obj::invoke(b, crate::units::rust_goal::EE_UNITS_GOAL_EVALUATE, (a, event)) != 0)
        }
        EE_UNITS_COND_GOAL_ELAPSED => {
            // (unsigned long)(gPhysics->mGameTime - GetStartTime()) >= (unsigned long)inMs
            let start = goal_obj::goal_start_time(b);
            let now = goal_obj::game_time();
            i64::from(now.wrapping_sub(start) >= c as u32)
        }
        EE_UNITS_COND_GOAL_TARGET => crate::combat::goal_attack::attack_of(b).target as i64,
        _ => return None,
    })
}

impl crate::units::uai_cond::UaiHost for ClsGame {
    fn behavior(&mut self, unit: u64) -> ee_data::tables::EeDataUnitBehaviorFields {
        let id = crate::units::rec::with_unit(unit, |u| u.complex.mBehavior).flatten();
        crate::world::unit_fields::behavior_fields(id).unwrap_or_default()
    }
    fn conversion(&mut self, priest: u64, target: u64) -> (bool, Option<bool>) {
        crate::units::ucp_people::game::conversion(priest, target)
    }
    fn uai(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64, io: &mut EeUnitsCondIo) -> i64 {
        if op == crate::units::uai_cond::EE_UNITS_UAI_WAIT_SCALE {
            return crate::units::uai_cond::UNIT_AI_WAIT_SCALE;
        }
        if let Some(v) = crate::units::cu_view::cond_host_view(op, a, b, c, io) {
            return v;
        }
        cond_host(op, a, b, c, d, Some(io))
    }
    fn uai_location(&mut self, unit: u64) -> [f32; 3] {
        CondHost::location(self, unit)
    }
}

/// Resolve the unit link, flags and optional condition body in the same
/// arena read. Evaluation can re-enter the game and must run after the read.
fn condition_goal(unit: u64, state: bool, event: Option<u32>) -> Option<(cond::Goal, bool)> {
    use crate::units::{goal_obj::GoalCall, rust_goal::EE_UNITS_GOAL_EVALUATE};
    let (info, check) = crate::units::host_fwd::with_world_unit(unit, |world, u| {
        if u.rts.mObjectKind.mValue != crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
            return None;
        }
        let id = if state { u.complex.mGoalState } else { u.complex.mActiveGoal }?;
        let record = world.goals().get(id);
        let info = cond::Goal::from_record(id.to_raw(), record);
        let check = event.map(|event| (GoalCall::from_record(id.to_raw(), EE_UNITS_GOAL_EVALUATE, record), event));
        Some((info, check))
    })??;
    let matched = check.is_some_and(|(call, event)| call.invoke((unit, u64::from(event))) != 0);
    Some((info, matched))
}

impl CondHost for ClsGame {
    fn unit_snap(&mut self, obj: u64) -> cond::CondUnit {
        crate::units::host_fwd::with_unit_and_class(obj, |world, u, cls| cond::CondUnit {
            uu: crate::units::uu::unit_record(world, obj),
            cx: u.complex.clone(),
            unit: u.unit,
            class: cls.map(|c| c.fields).unwrap_or_default(),
        })
        .unwrap_or_default()
    }
    fn goal_info(&mut self, unit: u64, state: bool) -> Option<cond::Goal> {
        condition_goal(unit, state, None).map(|(info, _)| info)
    }
    fn evaluate_active(&mut self, unit: u64, event: u32, flags: bool) -> cond::GoalAnswer {
        match condition_goal(unit, false, Some(event)) {
            Some((info, true)) => cond::GoalAnswer::Matched(info.obj),
            Some((info, false)) if flags => cond::GoalAnswer::Fallback(Some(info)),
            _ => cond::GoalAnswer::Fallback(None),
        }
    }
    fn class(&mut self, class: u64) -> EeUnitsUnitClassFields {
        class_fields(class)
    }
    fn location(&mut self, unit: u64) -> [f32; 3] {
        let m = self.0.location(unit);
        [m.m[0][3], m.m[1][3], m.m[2][3]]
    }
    fn op(&mut self, op: i32, a: u64, b: u64, c: i64, d: i64, io: &mut EeUnitsCondIo) -> i64 {
        if let Some(v) = cond_view(op, a, b, c, io) {
            return v;
        }
        // the unit's path (the paths lane's round 1: waypoints.rs)
        // SAFETY (each): the trigger's live complex unit `a`
        match op {
            cond::EE_UNITS_COND_AUTO_WAYPOINT => return i64::from(crate::units::waypoints::next_auto(a)),
            cond::EE_UNITS_COND_WAYPOINT_STEP => return crate::units::waypoints::waypoint_step(a, c),
            cond::EE_UNITS_COND_WAYPOINTS => {
                return crate::units::waypoints::with_list(a, |l| l.len()).unwrap_or(0) as i64;
            }
            _ => {}
        }
        if let Some(v) = cond_goal(op, a, b, c) {
            return v;
        }
        // the compound answers (uai_cond.rs over the C++ statements)
        if let Some(v) = crate::units::uai_cond::compound(self, op, a, b, c, io) {
            return v;
        }
        if let Some(v) = crate::units::cu_view::cond_host_view(op, a, b, c, io) {
            return v;
        }
        cond_host(op, a, b, c, d, Some(io))
    }
    fn landing(&mut self, class: u64, unit: u64, event: u32, animal: bool) -> Option<i32> {
        if animal {
            air::air_animal_condition(self, unit, event)
        } else {
            let fields = class_fields(class);
            air::landable_condition(self, class, &fields, unit, event)
        }
    }
}

/// `EEUnitClass::EvaluateCondition`: the answer (0, 1, 2), or a shot's kind for ee_combat's answer (-1 the torpedo,
/// -2 the missile, -3 the projectile).
pub fn ee_units_cls_condition(class: u64, unit: u64, event: u32) -> i32 {
    match cond::condition(&mut ClsGame(Game), class, unit, event) {
        Answer::Value(v) => v,
        Answer::Combat(CombatKind::Torpedo) => -1,
        Answer::Combat(CombatKind::Missile) => -2,
        Answer::Combat(CombatKind::Projectile) => -3,
    }
}

/// `EEUnitClass::BaseEvaluateCondition` (the common answer of the class `class`).
pub fn ee_units_cls_base_condition(class: u64, unit: u64, event: u32) -> i32 {
    let mut h = ClsGame(Game);
    let fields = CondHost::class(&mut h, class);
    cond::base(&mut h, class, &fields, unit, event)
}
