//! Transport, flight and building queries against live simulation records.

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

use crate::unit_ids::EEUnitGoalKind as K;
use crate::units::unit_queries::UnitQueries;
use crate::units::{rec, waypoints};

fn point([x, y, z]: [f32; 3]) -> Ge3DPoint {
    Ge3DPoint { x, y, z }
}

pub(super) fn current_goal(unit: u64) -> u64 {
    rec::with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw)).unwrap_or_default()
}
pub(super) fn movement_goal(unit: u64) -> Option<(u64, Ge3DPoint)> {
    UnitQueries { unit, class: 0 }.inspect_target(|target| {
        let goal = target.current_goal();
        Some((goal.handle, point(goal.movement()?.location)))
    })
}
pub(super) fn air_control(unit: u64) -> Option<crate::ids::AtcId> {
    rec::with_unit_and_class(unit, air_control_in).flatten()
}

pub(super) fn air_control_in(
    world: &crate::World,
    u: &crate::world::Unit,
    class: Option<&crate::world::UnitClass>,
) -> Option<crate::ids::AtcId> {
    let index = usize::try_from(i64::from(class?.fields.mAirTrafficType) - 1).ok()?;
    world.player(u.rts.mPlayer?)?.objects.mAirTraffic.get(index).copied().flatten()
}
pub(super) fn set_flight_goal(unit: u64, point: Ge3DPoint, keep_exploration: bool) {
    let goal = crate::units::goal_calls::ee_units_goal_new_location(
        false, point.x, point.y, point.z, true, false, 0., false, 0,
    );
    let keep = keep_exploration
        && UnitQueries { unit, class: 0 }.inspect_target(|target| target.current_goal().is_kind(K::kGoalExplore));
    if !keep {
        crate::units::cu_misc::clear_goal_queue(&mut crate::units::cu_body::game::Game::default(), unit, 0);
    }
    crate::units::goals::ee_units_unit_set_goal(unit, goal, keep, 0);
}

/// The game's world for the class bodies.
pub struct ClsGame(pub Game);

/// Whether the transport `unit` may unload at tile (x, y) (`EEUnitClass::CanUnloadAt`): the AI's can_unload test.
pub fn can_unload_unit(unit: u64, x: i32, y: i32) -> bool {
    let mut h = ClsGame(Game);
    let cls = tr::Cls(TrHost::unit(&mut h, unit).class);
    tr::can_unload_at(&mut h, cls, unit, x, y)
}

/// The naval building's `HasSunk` (the dock): the trigger's sunk test ([`cond::sunk`]) over the same statements.
pub(crate) fn has_sunk(unit: u64) -> bool {
    cond::sunk(&mut ClsGame(Game), unit)
}

impl TrHost for ClsGame {
    fn unload_origin(&mut self, unit: u64) -> (Tile, crate::units::uu_line::CombatCapture) {
        crate::units::uu_cases::read_records(|v| {
            let tile = crate::units::rec::unit_in(v.0, unit).map_or([0; 2], |u| [u.rts.mTileX, u.rts.mTileY]);
            (tile, crate::units::uu_line::CombatCapture::new(&v.0.shared.recording))
        })
    }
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
        point(rec::MapSource::Active(0).read(|_, m| m.tile_location(x, y)).flatten().unwrap_or_default())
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
        crate::astar::world_view::cm().is_some_and(|r| crate::astar::cm_queries::is_next_to_area(r, x, y, id))
    }
    fn adjacent_ids(&mut self, id: u16) -> Vec<u16> {
        crate::astar::world_view::cm().map(|r| crate::astar::cm_queries::adjacent_ids(r, id, false)).unwrap_or_default()
    }
    fn shore_in_region(&mut self, continent: u64, id: u16, kind: i32) -> Vec<Tile> {
        crate::astar::area_shore::ee_astar_continent_shore_in_regions(continent, &[id], kind)
            .into_iter()
            .map(|(x, y)| [x, y])
            .collect()
    }
    fn shore_next_to(&mut self, continent: u64, id: u16) -> Vec<Tile> {
        crate::astar::area_shore::ee_astar_continent_shore_next_to(continent, id)
            .into_iter()
            .map(|(x, y)| [x, y])
            .collect()
    }
    fn blocked(&mut self, player: u64, unit_type: u32, tile: u64) -> bool {
        // EEGetBlockingUnits' answer (ee_units_uu_tile_units_standing's, its note included)
        crate::units::uu_ffi::tile_units_standing(player, unit_type as i32, tile, false, 2).0
    }
    fn line_blocked(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) -> bool {
        self.0.line_blocked(x1, y1, x2, y2)
    }
    fn tile_line(&mut self, capture: &crate::units::uu_line::CombatCapture, from: Tile, to: Tile) -> Vec<Tile> {
        self.0.tile_line(capture, from, to, true, false)
    }
    fn tiles_in_radius(&mut self, at: Tile) -> Vec<Tile> {
        let mut tiles = Vec::new();
        crate::units::uu_ffi::tiles_in_radius(None, at[0], at[1], 2, true, &mut tiles);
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
        crate::units::u12a_small::game::cu_set_location(unit, point.x, point.y, point.z, false);
    }
    fn surrounding_tiles(&mut self, unit: u64) -> Vec<Tile> {
        // `unit->mUnitClass->GetSurroundingTiles(unit, tiles, 0, false)` (units round 21: was the host's)
        let class = crate::units::rec::unit_class_handle(unit);
        crate::units::uu_host::surrounding_tiles_of(class, unit, 0)
    }
    fn load_goal_tile(&mut self, unit: u64) -> Option<Tile> {
        UnitQueries { unit, class: 0 }.inspect_target(|target| {
            let goal = target.current_goal();
            if !goal.is_kind(K::kGoalLoadTransport) {
                return None;
            }
            Some(match &goal.record?.state {
                crate::world::GoalKind::Load(load) => load.unit_tile(),
                _ => [0; 2],
            })
        })
    }
    fn cargo(&mut self, unit: u64, index: i32) -> u64 {
        UnitQueries { unit, class: 0 }
            .inspect_link(|w, u| {
                let u = u.filter(|u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)?;
                Some(w.units().handle_of_opt(*u.complex.mCargo.get(usize::try_from(index).ok()?)?))
            })
            .unwrap_or_default()
    }
    fn container(&mut self, unit: u64) -> u64 {
        UnitQueries { unit, class: 0 }
            .inspect_link(|w, u| {
                let u = u.filter(|u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)?;
                Some(w.units().handle_of_opt(u.complex.mContainer))
            })
            .unwrap_or_default()
    }
    fn waypoints(&mut self, unit: u64) -> i32 {
        waypoints::with_list(unit, |l| l.len()).unwrap_or(0) as i32
    }
    fn next_waypoint(&mut self, unit: u64) -> Ge3DPoint {
        self.next_flight_point(unit).unwrap_or_default()
    }
    fn queue_goals(&mut self, unit: u64, index: i32) -> i32 {
        crate::units::goals::queue_len(unit, index as u32 as usize).unwrap_or(0) as i32
    }
    fn goal_kind(&mut self, unit: u64) -> i32 {
        self.0.goal_kind(unit)
    }
}

impl AirHost for ClsGame {
    fn flight_origin(&mut self, unit: u64) -> (GeTransformation, crate::units::uu_line::CombatCapture) {
        use crate::units::uu::PlacementRead;
        self.0.read_placement(|r| (r.transform(unit), r.capture()))
    }
    fn plain(&mut self, obj: u64) -> air::Plain {
        crate::units::host_fwd::with_unit_and_class(obj, |w, u, cls| {
            let mut p = air::Plain {
                tile: crate::units::rec::tile_handle_in(w, u.rts.mTile),
                velocity: u.complex.mVelocity,
                arrived: u.complex.mHasArrived,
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
        UnitQueries { unit, class: 0 }
            .inspect_link(|w, u| {
                let u = u.filter(|u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)?;
                Some({
                    let s = &w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats))?.fields;
                    (s.mMaxVelocity, s.mMaxAngularVelocity)
                })
            })
            .unwrap_or_default()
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
    fn tile_line(&mut self, capture: &crate::units::uu_line::CombatCapture, from: Tile, to: Tile) -> Vec<Tile> {
        self.0.tile_line(capture, from, to, true, false)
    }
    fn tiles_near_point(&mut self, point: Ge3DPoint, distance: f32) -> Vec<Tile> {
        let mut tiles = Vec::new();
        crate::units::uu_ffi::tiles_near_point([point.x, point.y, point.z], distance, &mut tiles);
        tiles
    }
}

impl FlightHost for ClsGame {
    fn home_base(&mut self, unit: u64) -> u64 {
        UnitQueries { unit, class: 0 }
            .inspect_link(|w, u| {
                let u = u.filter(|u| u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)?;
                Some(w.units().handle_of_opt(u.complex.mHomeBase))
            })
            .unwrap_or_default()
    }
    fn waypoints(&mut self, unit: u64) -> i32 {
        waypoints::with_list(unit, |l| l.len()).unwrap_or(0) as i32
    }
    fn next_waypoint(&mut self, unit: u64) -> Ge3DPoint {
        self.next_flight_point(unit).unwrap_or_default()
    }
    fn flight_target(&mut self, unit: u64) -> Option<Ge3DPoint> {
        UnitQueries { unit, class: 0 }
            .inspect_link(|world, u| air::flight_target(world, u?, world.goals().service.is_some()))
            .map(point)
    }
    fn drop_path(&mut self, unit: u64) {
        waypoints::drop_path_safe(unit);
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
        #[cfg(not(test))]
        crate::units::uca_air::fly_to_goal(
            &mut crate::units::uc_body::game::Game::default(),
            class,
            unit,
            [point.x, point.y, point.z],
        );
        #[cfg(test)]
        let _ = (class, unit, point);
    }
    fn runway_goal(&mut self, unit: u64, point: Ge3DPoint) {
        set_flight_goal(unit, point, true);
    }
}

impl BuildingHost for ClsGame {
    fn unit(&mut self, obj: u64) -> EeUnitsUuUnit {
        self.0.unit(obj)
    }
    fn gate_unit(&mut self, obj: u64) -> (EeUnitsUuUnit, bool) {
        self.0.inspect_unit(obj, Some(crate::units::uu::Overlap::Set(crate::units::cls_building::GATE_SET)))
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
        crate::units::host_fwd::is_space_map()
    }
    fn map_size(&mut self) -> i32 {
        rec::MapSource::Active(0).read(|_, m| m.rts.mSize as i32).unwrap_or(0)
    }
    fn continent_at(&mut self, x: i32, y: i32) -> u64 {
        self.0.continent_at(x, y)
    }
    fn hull_center(&mut self, continent: u64) -> Tile {
        let hc = crate::astar::objects::with_area(continent, |ar, _| ar.hull_center).unwrap_or_default();
        [hc.x as i32, hc.y as i32]
    }
    fn position(&mut self, unit: u64) -> [f32; 3] {
        self.0.position(unit)
    }
    fn units_near(&mut self, point: [f32; 3], radius: f32) -> Vec<u64> {
        // EEGetUnitsNear (ee_units_uu_units_near's units)
        crate::units::uu_ffi::units_near(point, radius)
    }
    fn enemy(&mut self, player: u64, other_id: i32) -> bool {
        self.0.enemy(player, other_id)
    }
    fn part(&mut self, complex: u64, next: bool) -> u64 {
        self.0.part(complex, next)
    }
}

impl ConditionHost for ClsGame {
    fn next_flight_point(&mut self, unit: u64) -> Option<Ge3DPoint> {
        waypoints::with_list(unit, |l| l.front().map(|w| point(w.location))).flatten()
    }
    fn position(&mut self, unit: u64) -> Ge3DPoint {
        let p = self.0.position(unit);
        Ge3DPoint { x: p[0], y: p[1], z: p[2] }
    }
    fn ground_height(&mut self, point: Ge3DPoint) -> f32 {
        #[cfg(not(test))]
        return crate::units::uca_air::ground_height(
            &mut crate::units::uc_body::game::Game::default(),
            0,
            [point.x, point.y, point.z],
        );
        #[cfg(test)]
        point.x
    }
    fn bomb_on_target(&mut self, class: u64, unit: u64) -> bool {
        crate::units::ucn_noted::ee_units_ucn_bomb_on_target(class, unit)
    }
    fn away_from_goal(&mut self, class: u64, unit: u64) -> bool {
        crate::units::ucn_noted::ee_units_ucn_away_from_goal(class, unit)
    }
    fn bomb_spent(&mut self, class: u64, unit: u64) -> Option<bool> {
        UnitQueries { unit, class }.inspect_link(|w, u| air::bomb_spent(w, class, u))
    }
    fn attack_target_alive(&mut self, unit: u64) -> bool {
        UnitQueries { unit, class: 0 }.inspect_link(|w, u| {
            let Some(goal) = u.and_then(|u| u.complex.mGoalState).and_then(|id| w.goals().get(id)) else {
                return false;
            };
            if goal.kind != K::kGoalAttackUnit as u8 {
                return false;
            }
            let crate::world::GoalKind::AttackUnit(attack) = &goal.state else { return false };
            w.units().get_by_handle(attack.target).is_some_and(|u| u.unit.mHitPoints > 0)
        })
    }
    fn goal_has_location(&mut self, unit: u64) -> bool {
        movement_goal(unit).is_some()
    }
    fn request_queued(&mut self, unit: u64) -> bool {
        // the unit in its air traffic control's landing or take-off queue
        let Some(control) = air_control(unit) else {
            return false;
        };
        let plane = unit as usize as *mut c_void;
        use crate::units::atc::{host_queue_position, AirportQueue};
        host_queue_position(control, plane, AirportQueue::Landing) >= 0
            || host_queue_position(control, plane, AirportQueue::Takeoff) >= 0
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

use crate::units::cls_condition::{self as cond, Answer, CombatKind, CondHost, MapCheck, Member, WaypointCheck};
use crate::units::uai_cond;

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
        let focus = if state { cond::Focus::CurrentGoal } else { cond::Focus::ActiveGoal };
        self.trigger_state(unit, focus).goal
    }
    fn evaluate_active(&mut self, unit: u64, event: u32, flags: bool) -> cond::GoalAnswer {
        let snapshot = self.trigger_state(unit, cond::Focus::Evaluate);
        // Dispatch only after releasing the world. A callback can replace the
        // current goal or attacker, but the fallback flags belong to this goal.
        if let (Some(info), Some(call)) = (snapshot.goal, snapshot.evaluation) {
            if call.invoke((unit, u64::from(event))) != 0 {
                return cond::GoalAnswer::Matched(info.obj);
            }
            return cond::GoalAnswer::Fallback(flags.then_some(info));
        }
        cond::GoalAnswer::Inactive { last_attacker: snapshot.last_attacker, cargo: snapshot.cargo }
    }
    fn class(&mut self, class: u64) -> EeUnitsUnitClassFields {
        class_fields(class)
    }
    fn location(&mut self, unit: u64) -> [f32; 3] {
        let m = self.0.location(unit);
        [m.m[0][3], m.m[1][3], m.m[2][3]]
    }
    fn trigger_state(&mut self, unit: u64, focus: cond::Focus) -> cond::TriggerState {
        UnitQueries { unit, class: 0 }.inspect_link(|world, source| cond::TriggerState::read(world, source, focus))
    }
    fn goal_elapsed(&mut self, unit: u64, goal: u64, ms: u32) -> bool {
        self.trigger_state(unit, cond::Focus::GoalClock(goal)).elapsed >= ms
    }
    fn goal_target(&mut self, _unit: u64, goal: u64) -> u64 {
        crate::combat::goal_attack::attack_of(goal).target
    }
    fn auto_waypoint(&mut self, unit: u64) -> bool {
        self.trigger_state(unit, cond::Focus::AutoWaypoint).auto_waypoint_queued
            && crate::units::waypoints::can_advance_auto_path(unit)
    }
    fn waypoint_step(&mut self, unit: u64, check: WaypointCheck) -> bool {
        crate::units::waypoints::waypoint_step(unit, check)
    }
    fn waypoints(&mut self, unit: u64) -> usize {
        crate::units::waypoints::with_list(unit, |l| l.len()).unwrap_or(0)
    }
    fn in_reach(&mut self, unit: u64, target: u64) -> bool {
        crate::units::u12a_small::is_in_reach(
            Default::default(),
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            target,
        )
    }
    fn can_reach(&mut self, unit: u64, target: u64) -> bool {
        crate::units::cu_small::reach(&mut crate::units::cu_body::game::Game::default(), unit, target, false)
    }
    fn condition_target(&mut self, unit: u64) -> u64 {
        crate::units::cu_world::condition_target(&mut crate::units::cu_body::game::Game::default(), unit)
    }
    fn distance_3d(&mut self, unit: u64, point: [f32; 3]) -> f32 {
        crate::units::uai_fwd_view::distance_3d(unit, point)
    }
    fn move_freely(&mut self, unit: u64) -> bool {
        crate::combat::cg_context::moves_freely(unit).unwrap_or(false)
    }
    fn conversion_cost(&mut self, unit: u64) -> i32 {
        crate::units::uc_host_fwd::conversion_cost(unit)
    }
    fn can_damage(&mut self, class: u64, family: u32, ammo: i32) -> bool {
        UnitQueries { unit: 0, class }.inspect_target(|target| {
            crate::units::rec::ClassRef::Handle(class).resolve(target.world).is_some_and(|c| {
                !c.fields.mIsFlare && target.world.unit_classes().damage_factor(family as i32, ammo) != 0.0
            })
        })
    }
    fn hit_distance(&mut self, unit: u64, target: u64) -> f32 {
        crate::combat::cg_query::cgq_hit_distance_squared(unit, target, -10000.0, -10000.0)
    }
    fn enemy_in_range(&mut self, unit: u64) -> bool {
        crate::combat::cg_query::cgq_is_enemy_within_range(unit)
    }
    fn can_convert(&mut self, unit: u64, target: u64) -> bool {
        crate::units::ucp_people::game::conversion(unit, target).0
    }
    fn frame_count(&mut self, unit: u64) -> u32 {
        let model = crate::units::host_fwd::unit_model_state(unit);
        model.assets.graphics.fields(model.handle).map_or(0, |g| g.mFrameCounts[model.animation])
    }
    fn sunk_top_z(&mut self, unit: u64) -> f32 {
        crate::units::uai_fwd_view::sunk_top_z(unit)
    }
    fn unit_behavior(&mut self, unit: u64) -> ee_data::tables::EeDataUnitBehaviorFields {
        uai_cond::UaiHost::behavior(self, unit)
    }
    fn drop_location(&mut self, unit: u64) -> (u64, [f32; 3]) {
        uai_cond::drop_location(self, unit)
    }
    fn response_range(&mut self, unit: u64) -> f32 {
        uai_cond::response_range(self, unit)
    }
    fn owner(&mut self, unit: u64) -> cond::Owner {
        uai_cond::owner(self, unit)
    }
    fn map_test(&mut self, unit: u64, test: MapCheck) -> bool {
        uai_cond::map_test(self, unit, test)
    }
    fn obstacle(&mut self, unit: u64) -> bool {
        uai_cond::obstacle(self, unit)
    }
    fn animal_fields(&mut self, animal: u64) -> ee_data::tables::EeDataAnimalFields {
        ee_data::db_tables::animals().fields(animal).unwrap_or_default()
    }
    fn attack_nearby(&mut self, unit: u64, _class: u64, goal: u64) -> bool {
        uai_cond::attack_nearby(self, unit, goal)
    }
    fn ground_z(&mut self, _unit: u64, point: [f32; 3]) -> f32 {
        uai_cond::UaiHost::ground_point(self, point)
    }
    fn has_build_target(&mut self, unit: u64) -> bool {
        uai_cond::UaiHost::has_queued_build(self, unit)
    }
    fn start_next_build(&mut self, unit: u64) -> bool {
        uai_cond::start_next_build(self, unit)
    }
    fn member(&mut self, unit: u64, class: u64, member: Member) -> bool {
        uai_cond::member(self, unit, class, member)
    }
    fn launch(&mut self, unit: u64, clearance: bool) -> bool {
        uai_cond::launch(self, unit, clearance)
    }
    fn landing(&mut self, class: u64, unit: u64, event: u32, animal: bool) -> Option<i32> {
        if animal {
            air::air_animal_condition(self, unit, event)
        } else {
            air::landable_condition(self, class, unit, event)
        }
    }
}

/// Resolve the condition directly, including any shot-specific goal test.
pub fn ee_units_cls_condition(class: u64, unit: u64, event: u32) -> i32 {
    use crate::combat::goals::CombatGoal;
    let kind = match cond::condition(&mut ClsGame(Game), class, unit, event) {
        Answer::Value(value) => return value,
        Answer::Combat(CombatKind::Torpedo) => CombatGoal::Torpedo,
        Answer::Combat(CombatKind::Missile) => CombatGoal::Missile,
        Answer::Combat(CombatKind::Projectile) => CombatGoal::Projectile,
    };
    let target = crate::combat::cg_query::cgq_shot_target(unit);
    crate::combat::cg_goal::game::condition(kind, unit, event, target, 0, class)
}

/// `EEUnitClass::BaseEvaluateCondition` (the common answer of the class `class`).
pub fn ee_units_cls_base_condition(class: u64, unit: u64, event: u32) -> i32 {
    let mut h = ClsGame(Game);
    let fields = CondHost::class(&mut h, class);
    cond::base(&mut h, class, &fields, unit, event)
}
