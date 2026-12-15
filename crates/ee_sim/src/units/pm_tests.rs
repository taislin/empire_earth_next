//! Tests of the physics models (pm.rs, pm_ground.rs, pm_air.rs) over a mock host: the dispatch by kind, the
//! steps' arithmetic against the C++ statements written out, the clip steps, the push, the bob, the collapse's draws.

// the units are boxed for stable record addresses; `c_long` casts; the C++'s constants and `* -1` as written
#![allow(clippy::vec_box, clippy::unnecessary_cast, clippy::neg_multiply, clippy::approx_constant)]

use std::collections::BTreeMap;

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge3DPlane, Ge3DPoint, GeOrientation, GeTransformation, GeVector};
use ee_base::math::um::{um_arctan2, um_cos};

use crate::units::physics::{self, EeUnitsSpeedIn};
use crate::units::pm::*;
use crate::units::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

#[derive(Default)]
struct MockUnit {
    rts: EeUnitsRtsUnitFields,
    unit: EeUnitsUnitFields,
    cx: EeUnitsComplexUnitFields,
    location: GeTransformation,
    angular: GeOrientation,
    orientation: GeOrientation,
    class: EeUnitsPmClass,
    stats: EeUnitsPmStats,
    waypoints: Vec<Ge3DPoint>,
    command: u32,
    goal_kind: u8,
    goal_location: Ge3DPoint,
    attack: u64,
    blocking: u64,
    arrived_within: f32,
    contacts: Vec<u64>,
    player: u32,
    transformations: u32,
    home: u64,
    tags: Option<Vec<Ge3DPoint>>,
}

#[derive(Default)]
struct World {
    mirror: Box<crate::World>,
    units: Vec<Box<MockUnit>>,
    /// tiles that exist (x, y) -> (terrain, units on it)
    tiles: BTreeMap<(i32, i32), (i32, Vec<u64>)>,
    blocked: Vec<u64>,
    randoms: Vec<f32>,
    draws: u32,
    notes: Vec<(u32, u32, usize)>,
    trampled: Vec<(u64, u64)>,
    gate_walk: Option<(u64, Vec<u64>)>,
    routed: Vec<u64>,
    ripples: Vec<(bool, Ge3DPoint)>,
    tick: EeUnitsPmTick,
}

fn ident() -> GeTransformation {
    GeTransformation::IDENTITY
}

fn at(x: f32, y: f32, z: f32, yaw: f32) -> GeTransformation {
    let mut t = ident();
    t.set_orientation(RotationOrder::Ypr, yaw, 0.0, 0.0);
    t.m[0][3] = x;
    t.m[1][3] = y;
    t.m[2][3] = z;
    t
}

impl World {
    fn new() -> World {
        World {
            tick: EeUnitsPmTick {
                tick_seconds: 0.025,
                ticks_per_second: 40.0,
                tick_time: 25.0,
                game_time: 1000,
                collision_period: 1,
                detection_flags: 15,
                trample_min: 0.5,
                height_epsilon: 0.01,
            },
            ..Default::default()
        }
    }

    fn add(&mut self, location: GeTransformation, radius: f32) -> u64 {
        let mut u = Box::<MockUnit>::default();
        u.location = location;
        u.cx.mCollisionRadius = radius;
        u.cx.mIsCollidable = 1;
        u.unit.mHitPoints = 100;
        u.rts.mUnitID = self.units.len() as _;
        u.rts.mTileX = location.x().floor() as _;
        u.rts.mTileY = location.y().floor() as _;
        u.class.cruise_altitude = 1.0;
        u.class.max_velocity = 2.0;
        u.class.slope_penalty = 1.0;
        u.class.tile_size = 1;
        u.stats = EeUnitsPmStats {
            max_velocity: 2.0,
            acceleration: 1.0,
            angular_acceleration: 3.0,
            max_angular_velocity: 2.0,
            scale: 1.0,
        };
        self.units.push(u);
        self.units.len() as u64
    }

    fn u(&mut self, obj: u64) -> &mut MockUnit {
        &mut self.units[obj as usize - 1]
    }

    fn view_of(&mut self, obj: u64) -> EeUnitsPmUnit {
        let u = self.u(obj);
        let _ = u;
        EeUnitsPmUnit { obj }
    }

    fn floor_tiles(&mut self, x0: i32, x1: i32, y0: i32, y1: i32) {
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.tiles.insert((x, y), (0, Vec::new()));
            }
        }
    }

    fn ctx(&mut self) -> Ctx<'_> {
        let t = self.tick;
        Ctx { h: self, t }
    }
}

impl PmHost for World {
    fn collapse_pose(&mut self, obj: u64, step: f32, epsilon: f32) -> (GeTransformation, bool) {
        let original = self.location(obj);
        let class = self.class(obj);
        let pose = crate::units::pm_ground::collapse_pose(original, class.unit_type, step, epsilon, || {
            self.draws += 1;
            self.randoms.remove(0)
        });
        (pose, class.category == CATEGORY_GATE)
    }
    fn noting(&mut self) -> bool {
        true
    }
    fn note(&mut self, kind: u32, id: u32, words: &[u32]) {
        self.notes.push((kind, id, words.len()));
    }
    fn view(&mut self, obj: u64) -> EeUnitsPmUnit {
        self.view_of(obj)
    }
    fn with_cx(&mut self, obj: u64, f: &mut dyn FnMut(&crate::units::unit_fields::EeUnitsComplexUnitFields)) {
        f(&self.u(obj).cx);
    }
    fn with_cx_mut(&mut self, obj: u64, f: &mut dyn FnMut(&mut crate::units::unit_fields::EeUnitsComplexUnitFields)) {
        f(&mut self.u(obj).cx);
    }
    fn rts_summary(&mut self, obj: u64) -> (u32, i32, i32) {
        let u = self.u(obj);
        (u.rts.mUnitID as u32, u.rts.mTileX as i32, u.rts.mTileY as i32)
    }
    fn hit_points(&mut self, obj: u64) -> i64 {
        self.u(obj).unit.mHitPoints as i64
    }
    fn class(&mut self, obj: u64) -> EeUnitsPmClass {
        self.u(obj).class
    }
    fn stats(&mut self, obj: u64) -> EeUnitsPmStats {
        self.u(obj).stats
    }
    fn location(&mut self, obj: u64) -> GeTransformation {
        self.u(obj).location
    }
    fn set_transformation(&mut self, obj: u64, t: &GeTransformation) {
        let u = self.u(obj);
        u.location = *t;
        u.transformations += 1;
    }
    fn refresh_transformation(&mut self, obj: u64) {
        self.u(obj).transformations += 1;
    }
    fn set_location(&mut self, obj: u64, t: &GeTransformation) {
        self.u(obj).location = *t;
    }
    fn set_location_point(&mut self, obj: u64, p: Ge3DPoint) {
        let u = self.u(obj);
        u.location.m[0][3] = p.x;
        u.location.m[1][3] = p.y;
        u.location.m[2][3] = p.z;
    }
    fn set_location_xy(&mut self, obj: u64, x: f32, y: f32) {
        let u = self.u(obj);
        u.location.m[0][3] = x;
        u.location.m[1][3] = y;
    }
    fn update_tile(&mut self, obj: u64, t: &GeTransformation) {
        self.u(obj).location = *t;
    }
    fn carrier_scale(&mut self, _obj: u64, _z: f32, _animal: bool) {}
    fn angular_velocity(&mut self, obj: u64) -> GeOrientation {
        self.u(obj).angular
    }
    fn steer(&mut self, obj: u64, rate: GeOrientation, facing: Option<GeOrientation>) {
        self.u(obj).angular = rate;
        if let Some(o) = facing {
            self.u(obj).orientation = o;
        }
    }
    fn orientation(&mut self, obj: u64) -> GeOrientation {
        self.u(obj).orientation
    }
    fn set_orientation(&mut self, obj: u64, o: GeOrientation) {
        self.u(obj).orientation = o;
    }
    fn motion(&mut self, obj: u64) -> MotionSample {
        let u = self.u(obj);
        MotionSample {
            speed: u.cx.mVelocity,
            linear: Rates {
                max: u.stats.max_velocity,
                accel: u.stats.acceleration,
                inverse_accel: 1. / u.stats.acceleration,
            },
            angular: Rates {
                max: u.stats.max_angular_velocity,
                accel: u.stats.angular_acceleration,
                inverse_accel: 1. / u.stats.angular_acceleration,
            },
            pitches: u.class.pitches_with_terrain != 0,
            rolls: u.class.rolls_with_terrain != 0,
            max_roll: u.class.max_roll,
            slope_penalty: u.class.slope_penalty,
        }
    }
    fn waypoint_count(&mut self, obj: u64) -> i32 {
        self.u(obj).waypoints.len() as i32
    }
    fn next_waypoint(&mut self, obj: u64) -> Option<Ge3DPoint> {
        self.u(obj).waypoints.first().copied()
    }
    fn first_waypoint_z(&mut self, obj: u64) -> f32 {
        self.u(obj).waypoints.first().map(|p| p.z).unwrap_or(0.0)
    }
    fn path_length(&mut self, obj: u64, io: &mut f32) {
        let u = self.u(obj);
        let l = Ge3DPoint { x: u.location.x(), y: u.location.y(), z: 0.0 };
        if let Some(p) = u.waypoints.last() {
            *io = l.distance_to(*p);
        }
    }
    fn path_start(&mut self, obj: u64) -> Ge3DPoint {
        self.u(obj).waypoints.first().copied().unwrap_or_default()
    }
    fn command_type(&mut self, obj: u64) -> u32 {
        self.u(obj).command
    }
    fn model_parts(&mut self, _obj: u64) -> i32 {
        0
    }
    fn frame_time(&mut self, _obj: u64, _animation: u32) -> u32 {
        400
    }
    fn tile_of(&mut self, obj: u64) -> u64 {
        let u = self.u(obj);
        tile_key(u.rts.mTileX as i32, u.rts.mTileY as i32)
    }
    fn goal_kind(&mut self, obj: u64) -> u8 {
        self.u(obj).goal_kind
    }
    fn attack_target(&mut self, obj: u64) -> u64 {
        self.u(obj).attack
    }
    fn heal_target(&mut self, _obj: u64) -> u64 {
        0
    }
    fn is_cast_goal(&mut self, _obj: u64) -> bool {
        false
    }
    fn goal_location(&mut self, obj: u64) -> Ge3DPoint {
        self.u(obj).goal_location
    }
    fn calamity_target_location(&mut self, _obj: u64) -> Ge3DPoint {
        Ge3DPoint::default()
    }
    fn goal_facing(&mut self, _obj: u64, _yaw: &mut f32) -> bool {
        false
    }
    fn gather_resource(&mut self, _obj: u64) -> u64 {
        0
    }
    fn build_target(&mut self, _obj: u64) -> u64 {
        0
    }
    fn resource_type(&mut self, _unit: u64) -> u32 {
        0
    }
    fn unit_complex(&mut self, unit: u64) -> u64 {
        unit
    }
    fn unit_tile(&mut self, unit: u64) -> (i32, i32) {
        let u = self.u(unit);
        (u.rts.mTileX as i32, u.rts.mTileY as i32)
    }
    fn unit_category(&mut self, unit: u64) -> u32 {
        self.u(unit).class.category
    }
    fn flies_over(&mut self, _unit: u64) -> bool {
        false
    }
    fn has_arrived(&mut self, obj: u64, distance: f32) -> bool {
        distance < self.u(obj).arrived_within
    }
    fn is_swimming(&mut self, _obj: u64) -> bool {
        false
    }
    fn place_on_ground(&mut self, _obj: u64, _p: Ge3DPoint) {}
    fn height_at(&mut self, _obj: u64, p: Ge3DPoint) -> f32 {
        p.z
    }
    fn set_animation(&mut self, obj: u64, a: i32, _b: i32, paused: bool) {
        let u = self.u(obj);
        u.cx.mAnimation = a as _;
        u.cx.mIsAnimationPaused = paused;
    }
    fn set_blocking_unit(&mut self, obj: u64, blocker: u64) {
        self.u(obj).blocking = blocker;
    }
    fn clear_goal_queue(&mut self, obj: u64) {
        self.u(obj).goal_kind = 0;
    }
    fn start_action(&mut self, obj: u64, action: i32) {
        self.u(obj).command = action as u32;
    }
    fn action_changed(&mut self, _obj: u64) {}
    fn can_stand_on(&mut self, _obj: u64, x: i32, y: i32) -> bool {
        self.tiles.get(&(x, y)).map(|t| t.1.is_empty()).unwrap_or(false)
    }
    fn push_inputs(&mut self, obj: u64, other: u64) -> PushInputs {
        PushInputs {
            motion: self.collision_motion(obj),
            final_waypoint: (self.waypoint_count(obj) == 1).then(|| self.path_start(obj)),
            friendly: self.u(obj).player == self.u(other).player,
        }
    }
    fn trample(&mut self, obj: u64, other: u64) {
        self.trampled.push((obj, other));
    }
    fn push_motion(
        &mut self,
        obj: u64,
        speed: f32,
        tick: &EeUnitsPmTick,
    ) -> (crate::units::motion::EeUnitsPushIn, crate::units::motion::EeUnitsPush) {
        let unit = self.u(obj);
        let id = unit.rts.mUnitID;
        let input = crate::units::motion::EeUnitsPushIn {
            period: tick.collision_period,
            max_velocity: speed,
            tick_seconds: tick.tick_seconds,
            loc_x: unit.location.x(),
            loc_y: unit.location.y(),
            push_x: unit.cx.mPushVelocityX,
            push_y: unit.cx.mPushVelocityY,
        };
        let result = self
            .mirror
            .with_unit_store_ctx(|s, d| crate::units::motion::step_push(s, &mut d.unit_notes().reads, id, obj, &input));
        (input, result)
    }
    fn level_roll(&mut self, obj: u64, before: f32, elapsed: f32) -> f32 {
        let id = self.u(obj).rts.mUnitID;
        let roll = self.mirror.with_unit_store_ctx(|s, d| {
            crate::units::motion::step_roll(s, &mut d.unit_notes().reads, id, obj, before, elapsed)
        });
        self.u(obj).cx.mRoll = roll;
        roll
    }
    fn contact_snapshot(&mut self, obj: u64) -> Vec<u64> {
        self.u(obj).contacts.clone()
    }
    fn contact_count(&mut self, obj: u64) -> i32 {
        self.u(obj).contacts.len() as i32
    }
    fn contact_gate(&mut self, obj: u64) -> i32 {
        if let Some((source, visited)) = &mut self.gate_walk {
            visited.push(obj);
            let source = *source;
            self.u(source).contacts.clear();
            return 2;
        }
        0
    }
    fn tile(&mut self, x: i32, y: i32) -> u64 {
        if self.tiles.contains_key(&(x, y)) {
            tile_key(x, y)
        } else {
            0
        }
    }
    fn tile_info(&mut self, tile: u64) -> EeUnitsPmTile {
        let (x, y) = key_tile(tile);
        EeUnitsPmTile { terrain_type: self.tiles.get(&(x, y)).map(|t| t.0).unwrap_or(0), ai_value: 0, height: 0.0 }
    }
    fn tile_units(&mut self, tile: u64) -> Vec<u64> {
        self.tiles[&key_tile(tile)].1.clone()
    }
    fn is_edge_tile(&mut self, _x: i32, _y: i32) -> bool {
        false
    }
    fn can_move_on_terrain(&mut self, _obj: u64, terrain: i32) -> bool {
        terrain == 0
    }
    fn passable_by(&mut self, unit: u64, _obj: u64) -> bool {
        !self.blocked.contains(&unit)
    }
    fn unbuilt_land_building(&mut self, _unit: u64) -> bool {
        false
    }
    fn ground_point(&mut self, p: Ge3DPoint) -> Ge3DPoint {
        Ge3DPoint { z: 0.0, ..p }
    }
    fn terrain_pitch(&mut self, _t: &GeTransformation) -> f32 {
        0.0
    }
    fn terrain_roll(&mut self, _t: &GeTransformation) -> f32 {
        0.0
    }
    fn edge_planes(&mut self) -> [Ge3DPlane; 4] {
        [Ge3DPlane::default(); 4]
    }
    fn mesh_ground(&mut self, _x: f32, _y: f32) -> f32 {
        0.0
    }
    fn adjust_dive_depth(&mut self, _obj: u64, _io: &mut Ge3DPoint) {}
    fn splash(&mut self, _obj: u64, _p: Ge3DPoint) {}
    fn death_effect(&mut self, _obj: u64) {}
    fn impact_decal(&mut self, _obj: u64, _p: Ge3DPoint) {}
    fn record_arrival(&mut self, obj: u64, arrived: bool, ripple: Option<Ge3DPoint>) {
        self.u(obj).cx.mHasArrived = arrived;
        if let Some(at) = ripple {
            self.ripples.push((arrived, at));
        }
    }
    fn home_base(&mut self, obj: u64) -> HomeBase {
        let carrier = self.u(obj).home;
        if carrier == 0 {
            return HomeBase::default();
        }
        let unit = self.u(carrier);
        HomeBase { carrier, location: unit.location, velocity: unit.cx.mVelocity }
    }
    fn carrier_tag_count(&mut self, carrier: u64) -> i32 {
        self.u(carrier).tags.as_ref().map_or(-1, |t| t.len() as i32)
    }
    fn carrier_tag(&mut self, carrier: u64, index: i32) -> Ge3DPoint {
        self.u(carrier).tags.as_ref().unwrap()[index as usize]
    }
    fn route_dock_waypoint(&mut self, obj: u64, orientation: GeOrientation) {
        self.set_orientation(obj, orientation);
        self.routed.push(obj);
    }
    fn collapse(&mut self, obj: u64, transform: &GeTransformation, _gate: bool) -> Option<[u64; 2]> {
        self.set_location(obj, transform);
        None
    }
    fn projectile_step0(&mut self, obj: u64) {
        self.u(obj).command = 0x5030;
    }
    fn projectile_step2(&mut self, obj: u64) {
        self.u(obj).command = 0x5032;
    }
    fn missile_step0(&mut self, obj: u64) {
        self.u(obj).command = 0x4d30;
    }
}

/// a tile's mock pointer (never 0)
fn tile_key(x: i32, y: i32) -> u64 {
    (((x + 1000) as u64) << 16) | (y + 1000) as u64
}

fn key_tile(k: u64) -> (i32, i32) {
    (((k >> 16) & 0xffff) as i32 - 1000, (k & 0xffff) as i32 - 1000)
}

#[test]
fn the_kinds_are_the_singletons_order() {
    assert_eq!(Kind::from_index(0), Some(Kind::Land));
    assert_eq!(Kind::from_index(3), Some(Kind::Hovercraft));
    assert_eq!(Kind::from_index(9), Some(Kind::SeaAnimal));
    assert_eq!(Kind::from_index(11), Some(Kind::Spaceship));
    assert_eq!(Kind::from_index(12), None);
    assert_eq!(Kind::from_index(-1), None);
    for index in 0..12 {
        let address = ee_units_pm_model(index) as usize;
        assert_eq!(Kind::from_index(index).map(|k| k as i32), Some(index));
        assert_eq!(model_kind_of_raw(address), Some(index));
        assert_eq!(model_kind_of_raw(address + 1), None);
    }
    assert!(Kind::SeaAnimal.is_submerged() && Kind::SubmergedNaval.is_submerged() && !Kind::Naval.is_submerged());
}

#[test]
fn live_motion_reads_the_owner_and_records_unmirrored_members() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.rts.mUnitID = 13;
    unit.physical_model.location = at(9., 7., 1., 0.);
    unit.complex.mPushVelocityX = 3.;
    unit.complex.mPushVelocityY = -1.;
    unit.complex.mRoll = 0.25;
    let (id, handle) = world.units_mut().insert(unit, true);
    let tick = EeUnitsPmTick { tick_seconds: 0.025, collision_period: 2, ..Default::default() };
    let (input, push) = UnitStep::new(&mut world, handle, false).push_motion(2., &tick);
    assert_eq!([input.push_x, input.push_y, input.loc_x, input.loc_y], [3., -1., 9., 7.]);
    assert_eq!(push, crate::units::motion::push(3., -1., 2, 2., 0.025, 9., 7.));
    let roll = UnitStep::new(&mut world, handle, false).level_roll(0.25, tick.tick_seconds);
    assert_eq!(roll, crate::units::motion::roll_decay(0.25, tick.tick_seconds));
    assert_eq!(world.units().get(id).unwrap().complex.mRoll, roll);
    assert_eq!(world.shared.recording.unit_notes().reads.unrecorded, 2);
}

#[test]
fn idle_dispatch_keeps_pending_contacts_roll_and_collision_time() {
    let mut unit = crate::world::Unit::new(true);
    unit.unit.mHitPoints = 1;
    unit.complex.mCurrentPhysicsAction = 3;
    unit.complex.mIsCollidable = 1;
    unit.complex.mVelocity = -0.;
    let idle = StepInputs::from_unit(&unit);
    assert!(idle.alive && idle.stationary && !idle.after_step_pending);
    unit.add_contact_head(9);
    assert!(StepInputs::from_unit(&unit).after_step_pending);
    unit.complex.mIsCollidable = 0;
    assert!(!StepInputs::from_unit(&unit).after_step_pending);
    unit.complex.mRoll = 0.3;
    assert!(StepInputs::from_unit(&unit).after_step_pending);
    unit.complex.mRoll = 0.;
    unit.complex.mCollisionResolutionCount = 1.;
    unit.complex.mAngularVelocity.yaw = 0.01;
    let moving = StepInputs::from_unit(&unit);
    assert!(moving.after_step_pending && !moving.stationary);
}

#[test]
fn only_step_zero_captures_flight_contact_before_dispatch() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    world.collision_period = 7;
    let mut u = Box::new(crate::world::Unit::new(true));
    u.physical_model.location.m[0][3] = 4.;
    u.complex.mFlightTime = 123;
    let (id, handle) = world.units_mut().insert(u, false);
    let step = UnitStep::new(&mut world, handle, false);
    let StepStart::Movement(tick) = StepStart::prepare(step, Kind::Projectile, 2) else { panic!("unexpected launch") };
    assert_eq!(tick.collision_period, 7);
    assert_eq!(world.units().get(id).unwrap().complex.mInitialContactLocation.x, 0.);
    let start = StepStart::prepare(UnitStep::new(&mut world, handle, false), Kind::Projectile, 0);
    let StepStart::Projectile(arc) = start else { panic!("expected launch") };
    assert_eq!(arc.flight_time_ms, 123);
    assert_eq!(world.units().get(id).unwrap().complex.mInitialContactLocation.x, 4.);
    world.units_mut().get_mut(id).unwrap().physical_model.location.m[0][3] = 5.;
    let start = StepStart::prepare(UnitStep::new(&mut world, handle, false), Kind::Missile, 0);
    assert!(matches!(start, StepStart::Missile(123)));
    assert_eq!(world.units().get(id).unwrap().complex.mInitialContactLocation.x, 5.);
}

#[test]
fn turning_and_speed_inputs_follow_the_live_class_and_waypoints() {
    use crate::units::pm_flight::{speed_input_in, turn_input_in};
    let mut world = crate::World::new();
    let mut unit = crate::world::Unit::new(true);
    let mut class = crate::world::UnitClass::new();
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mAcceleration = 1.25;
    stats.fields.mMaxAngularVelocity = 1.5;
    unit.unit.mStats = crate::ids::StatsHandle::from_u64(world.register_upgrade(stats));
    unit.complex.mAngularVelocity.yaw = -0.125;
    unit.complex.mVelocity = 2.;
    class.fields.mSlopeSpeedPenalty = 0.25;
    class.fields.mFiresBroadside = true;
    class.fields.mFacingOffset = 0.5;
    unit.waypoints = Some(Box::default());
    unit.waypoints.as_mut().unwrap().add([3., 4., 0.], [0.; 3]);
    let motion = MotionSample::read(&world, &unit, Some(&class));
    assert_eq!((motion.speed, motion.angular.max, motion.linear.accel), (2., 1.5, 1.25));
    let group = world.groups_mut().alloc(Default::default());
    unit.complex.mActiveGroup = Some(group);
    let fields = &mut world.groups_mut().get_mut(group).unwrap().fields;
    fields.mMovesTogether = true;
    fields.mAcceleration = 3.;
    fields.mInverseAcceleration = 0.33;
    let grouped = MotionSample::read(&world, &unit, Some(&class));
    assert_eq!((grouped.linear.accel, grouped.linear.inverse_accel), (3., 0.33));
    world.groups_mut().remove(group);
    let first = speed_input_in(&world, &unit, Some(&class), false);
    assert_eq!((first.speed, first.accel, first.slope_penalty), (2., 1.25, 0.25));
    assert_eq!((first.waypoints, first.path_length), (1, 0.));
    unit.waypoints.as_mut().unwrap().add([3., 4., 2.], [0.; 3]);
    let next = speed_input_in(&world, &unit, Some(&class), true);
    assert_eq!((next.waypoints, next.path_length, next.slope_penalty), (2, 7., 0.));
    let aim = turn_input_in(&world, &unit, Some(&class), true);
    assert_eq!((aim.max, aim.rate, aim.broadside, aim.facing_offset), (1.5, -0.125, 1, 0.5));
    let forward = turn_input_in(&world, &unit, Some(&class), false);
    assert_eq!((forward.broadside, forward.facing_offset), (0, 0.));
}

#[test]
fn the_projectile_and_missile_steps_are_the_hosts() {
    let mut w = World::new();
    let p = w.add(ident(), 0.1);
    let view = w.view_of(p);
    step(&mut w.ctx(), Kind::Projectile, view);
    assert_eq!(w.u(p).command, 0x5030);
    w.u(p).cx.mCurrentPhysicsAction = 2;
    step(&mut w.ctx(), Kind::Projectile, view);
    assert_eq!(w.u(p).command, 0x5032);
    w.u(p).cx.mCurrentPhysicsAction = 0;
    step0(&mut w.ctx(), Kind::Missile, view);
    assert_eq!(w.u(p).command, 0x4d30);
}

#[test]
fn a_land_unit_without_a_waypoint_stays() {
    let mut w = World::new();
    w.floor_tiles(0, 20, 0, 20);
    let a = w.add(at(10.5, 10.5, 0.0, 0.0), 0.5);
    let view = w.view_of(a);
    step0(&mut w.ctx(), Kind::Land, view);
    assert_eq!(w.u(a).transformations, 0);
    assert_eq!(w.u(a).cx.mVelocity, 0.0);
}

#[test]
fn a_land_unit_drives_toward_its_waypoint() {
    let mut w = World::new();
    w.floor_tiles(0, 30, 0, 30);
    let a = w.add(at(10.5, 10.5, 0.0, 0.0), 0.5);
    w.u(a).waypoints = vec![Ge3DPoint { x: 10.5, y: 20.5, z: 0.0 }];
    w.u(a).cx.mVelocity = 1.0;
    let view = w.view_of(a);
    step0(&mut w.ctx(), Kind::Land, view);
    // the speed: Accelerate's mode 3 (accelerate) from 1 by the acceleration times the tick
    let i = EeUnitsSpeedIn {
        tick_seconds: 0.025,
        speed: 1.0,
        max_speed: 2.0,
        accel: 1.0,
        waypoints: 1,
        ..Default::default()
    };
    let speed = physics::accelerate(&i, 10.0, MotionMode::Accelerate);
    assert_eq!(w.u(a).cx.mVelocity.to_bits(), speed.to_bits());
    // heading north (yaw 0), moved by speed * tick along +y, on the ground
    let l = w.u(a).location;
    let forward = l.apply_vector(GeVector { x: 0.0, y: speed * 0.025, z: 0.0 });
    assert_eq!(l.y().to_bits(), (10.5f32 + forward.y).to_bits());
    assert_eq!(l.z(), 0.0);
    assert_eq!(w.u(a).transformations, 1);
    // the turn and the speed noted (USST kinds 5, 9, 8)
    let kinds: Vec<u32> = w.notes.iter().map(|n| n.0).collect();
    assert_eq!(kinds, vec![5, 9, 8]);
    assert_eq!(w.notes[0].2, 14);
    assert_eq!(w.notes[1].2, 15);
    assert_eq!(w.notes[2].2, 8);
}

#[test]
fn a_blocker_on_the_waypoints_tile_blocks_the_land_step() {
    let mut w = World::new();
    w.floor_tiles(0, 30, 0, 30);
    let a = w.add(at(10.5, 10.98, 0.0, 0.0), 0.5);
    let b = w.add(at(10.5, 11.5, 0.0, 0.0), 0.5);
    w.tiles.get_mut(&(10, 11)).unwrap().1.push(b);
    w.blocked.push(b);
    w.u(a).waypoints = vec![Ge3DPoint { x: 10.5, y: 11.5, z: 0.0 }];
    let view = w.view_of(a);
    let mut io = Ge3DPoint { x: 10.5, y: 11.03, z: 0.0 };
    let mv = GeVector { x: 0.0, y: 0.05, z: 0.0 };
    let moved = clip_step(&mut w.ctx(), Kind::Land, view, mv, &mut io);
    assert!(!moved);
    assert_eq!(w.u(a).blocking, b);
    assert_eq!(w.u(a).cx.mCollisionState, 2);
    assert_eq!(io.y.to_bits(), (11.03f32 - 0.05).to_bits());
    // not slowed: no collision time
    assert_eq!(w.u(a).cx.mCollisionResolutionCount, 0.0);
}

#[test]
fn a_step_off_the_map_is_undone_along_the_whole_move() {
    let mut w = World::new();
    w.floor_tiles(0, 5, 0, 5);
    let mut io = Ge3DPoint { x: 6.2, y: 2.5, z: 0.5 };
    let mv = GeVector { x: 0.5, y: 0.25, z: 0.125 };
    assert!(!clip_step_base(&mut w.ctx(), mv, &mut io));
    assert_eq!((io.x, io.y, io.z), (mv.x * -1.0 + 6.2, mv.y * -1.0 + 2.5, mv.z * -1.0 + 0.5));
    let mut io = Ge3DPoint { x: 2.2, y: 2.5, z: 0.0 };
    assert!(clip_step_base(&mut w.ctx(), mv, &mut io));
}

#[test]
fn a_ship_bobs_with_game_time() {
    let mut w = World::new();
    let s = w.add(at(4.5, 4.5, 0.0, 0.3), 1.0);
    w.u(s).class.bob_pitch = 0.1;
    w.u(s).class.bob_height = 0.2;
    w.u(s).cx.mF220 = 3.1;
    let view = w.view_of(s);
    apply_bob(&mut w.ctx(), Kind::Naval, view);
    let mut phase = 25.0f32 * 0.001_570_796_5 + 3.1;
    while phase > 3.141_592_7 {
        phase -= 6.283_185_5;
    }
    assert_eq!(w.u(s).cx.mF220.to_bits(), phase.to_bits());
    let bob = (um_cos(1.570_796_4 - phase) + 1.0) * 0.5;
    assert_eq!(w.u(s).location.z().to_bits(), (-(0.2f32 * bob)).to_bits());
    // the heading kept
    let l = w.u(s).location;
    let f = l.apply_vector(GeVector { x: 0.0, y: 1.0, z: 0.0 });
    assert!((um_arctan2(-f.x, f.y) - 0.3).abs() < 1e-3);
    // the land model has no bob
    apply_bob(&mut w.ctx(), Kind::Land, view);
    assert_eq!(w.u(s).transformations, 1);
}

#[test]
fn overlapping_units_push_each_other_and_a_large_enemy_tramples() {
    let mut w = World::new();
    let a = w.add(at(10.0, 10.0, 0.0, 0.0), 1.0);
    let b = w.add(at(10.6, 10.4, 0.0, 0.0), 0.5);
    w.u(b).player = 1;
    w.u(a).cx.mVelocity = 1.0;
    let (ua, ub) = (w.view_of(a), w.view_of(b));
    assert!(!push(&mut w.ctx(), ua, ub));
    let (dx, dy) = (10.0f32 - 10.6, 10.0f32 - 10.4);
    let reach = (0.5f32 + 1.0) * 0.5;
    let reach_sq = reach * reach;
    let (xs, ys) = (dx * dx, dy * dy);
    let dist = ys + xs;
    let share = xs / dist;
    let p = (reach_sq - dist) * (1.0 / 0.5);
    // dx and dy below 0: the other is pushed +x, +y
    assert_eq!(w.u(b).cx.mPushVelocityX.to_bits(), (0.0f32 + p * share).to_bits());
    assert_eq!(w.u(b).cx.mPushVelocityY.to_bits(), (0.0f32 + (1.0 - share) * p).to_bits());
    // the other stands, is smaller and an enemy past the minimum distance: trampled
    assert_eq!(w.trampled, vec![(a, b)]);
    // a friend is not
    w.u(b).player = 0;
    w.trampled.clear();
    push(&mut w.ctx(), ua, ub);
    assert!(w.trampled.is_empty());
}

#[test]
fn a_collapsing_building_draws_twice_and_sinks() {
    let mut w = World::new();
    let b = w.add(at(7.5, 8.5, 0.2, 0.0), 2.0);
    w.u(b).class.unit_type = 0x10;
    w.randoms = vec![0.25, 0.75];
    w.u(b).cx.mCurrentPhysicsAction = 2;
    let view = w.view_of(b);
    step(&mut w.ctx(), Kind::Building, view);
    assert_eq!(w.draws, 2);
    let l = w.u(b).location;
    assert_eq!(l.x().to_bits(), (7.5f32 + (0.5 - 0.25) * 0.01).to_bits());
    assert_eq!(l.y().to_bits(), ((0.5f32 - 0.75) * 0.01 + 8.5).to_bits());
    assert_eq!(l.z().to_bits(), (0.2f32 - 0.025 * 0.13).to_bits());
}

#[test]
fn the_bank_follows_the_turn_rate_beyond_a_tenth() {
    let mut w = World::new();
    let a = w.add(ident(), 1.0);
    w.u(a).class.max_roll = 0.6;
    let view = w.view_of(a);
    assert_eq!(compute_roll(&mut w.ctx(), Kind::Airplane, view, 0.1), 0.0);
    let r = compute_roll(&mut w.ctx(), Kind::SeaAnimal, view, 1.0);
    let want = ((1.0f32 / 2.0 - 0.100_000_024) * 1.111_111_2) * 0.6;
    assert_eq!(r.to_bits(), want.to_bits());
    let r = compute_roll(&mut w.ctx(), Kind::AirAnimal, view, -1.0);
    let want = ((-1.0f32 / 2.0 + 0.100_000_024) * 1.111_111_2) * 0.6;
    assert_eq!(r.to_bits(), want.to_bits());
    // the helicopter rolls only when its class does; the others never
    assert_eq!(compute_roll(&mut w.ctx(), Kind::Helicopter, view, 1.0), 0.0);
    assert_eq!(compute_roll(&mut w.ctx(), Kind::Land, view, 1.0), 0.0);
}

#[test]
fn sea_animal_dives_emit_once_at_the_surface_after_arrival() {
    let mut w = World::new();
    let obj = w.add(at(3., 3., 0.01, 0.), 1.);
    let u = w.u(obj);
    u.arrived_within = 0.1;
    u.waypoints.push(Ge3DPoint { x: 3., y: 3., z: -0.01 });
    let view = w.view_of(obj);
    for _ in 0..2 {
        step0(&mut w.ctx(), Kind::SeaAnimal, view);
    }
    assert_eq!(w.ripples.len(), 1);
    let (arrived, position) = w.ripples[0];
    assert!(arrived);
    assert_eq!(position.z, 0.);
}

#[test]
fn the_sea_animal_circles_until_order_five() {
    let mut w = World::new();
    let a = w.add(at(3.0, 3.0, -0.5, 0.0), 1.0);
    w.u(a).angular.yaw = 0.5;
    w.u(a).cx.mCurrentPhysicsOrder = 0;
    let view = w.view_of(a);
    let from = Ge3DPoint::default();
    let (left, rate, heading) = turn_toward(&mut w.ctx(), Kind::SeaAnimal, view, from, from, false);
    assert_eq!(left, 0.0);
    assert_eq!(rate.to_bits(), (0.5f32 - 3.0 * 0.025).to_bits());
    assert_eq!(heading.to_bits(), (rate * 0.025 + 0.0).to_bits());
    w.u(a).cx.mCurrentPhysicsOrder = 1;
    let (_, rate, _) = turn_toward(&mut w.ctx(), Kind::AirAnimal, view, from, from, false);
    assert_eq!(rate.to_bits(), (3.0f32 * 0.025 + 0.5).to_bits());
    // the airplane turns steadily (noted as kind 7), the spaceship too
    w.notes.clear();
    turn_toward(&mut w.ctx(), Kind::Airplane, view, from, from, false);
    turn_toward(&mut w.ctx(), Kind::Spaceship, view, from, from, false);
    assert_eq!(w.notes.iter().map(|n| n.0).collect::<Vec<_>>(), vec![7, 7]);
}

#[test]
fn an_idle_unit_without_contacts_rests_and_the_roll_levels() {
    let mut w = World::new();
    let a = w.add(ident(), 1.0);
    w.u(a).cx.mRoll = 0.3;
    w.u(a).cx.mCollisionResolutionCount = 0.0;
    let view = w.view_of(a);
    after_step(&mut w.ctx(), Kind::Naval, view);
    let want = 0.3f32 - 0.025 * 0.5;
    assert_eq!(w.u(a).cx.mRoll.to_bits(), want.to_bits());
    // the airplanes have no after-step
    w.u(a).cx.mRoll = 0.3;
    after_step(&mut w.ctx(), Kind::Airplane, view);
    assert_eq!(w.u(a).cx.mRoll, 0.3);
}

#[test]
fn a_stuck_unit_gives_up_to_idle() {
    let mut w = World::new();
    let a = w.add(ident(), 1.0);
    w.u(a).cx.mVelocity = 1.0;
    w.u(a).cx.mCollisionState = 2;
    w.u(a).goal_kind = 1;
    let view = w.view_of(a);
    give_up(&mut w.ctx(), view);
    assert_eq!(w.u(a).cx.mVelocity, 0.0);
    assert_eq!(w.u(a).cx.mCurrentPhysicsAction, 6);
    assert_eq!(w.u(a).cx.mCollisionState, 0);
    assert_eq!(w.u(a).command, 5000);
    assert_eq!(w.u(a).goal_kind, 0);
}

// ---- the carrier planes' deck walk (pm_air.rs docked, follow_carrier; EEPMAirplane::IsDocked, FollowCarrier,
// OrientOnCarrier written out)

fn deck_world() -> (World, u64, u64) {
    let mut w = World::new();
    w.floor_tiles(0, 20, 0, 20);
    let carrier = w.add(at(10.0, 10.0, 0.0, 0.5), 3.0);
    let plane = w.add(at(10.5, 10.5, 0.2, 0.0), 0.5);
    w.u(carrier).tags = Some(vec![
        Ge3DPoint { x: 9.0, y: 9.5, z: 0.4 },
        Ge3DPoint { x: 9.5, y: 10.0, z: 0.4 },
        Ge3DPoint { x: 11.0, y: 11.5, z: 0.4 },
    ]);
    let p = w.u(plane);
    p.home = carrier;
    p.class.air_traffic_type = 2;
    p.command = ACTION_TAXI;
    p.cx.mIsClearanceGranted = true;
    p.waypoints = vec![Ge3DPoint { x: 10.2, y: 10.7, z: 0.4 }];
    (w, carrier, plane)
}

#[test]
fn docked_needs_a_carrier_plane_taxiing_with_clearance_short_of_the_deck() {
    let (mut w, carrier, plane) = deck_world();
    let u = w.view_of(plane);
    assert!(crate::units::pm_air::docked(&mut w.ctx(), u));
    w.u(plane).waypoints = vec![Ge3DPoint { x: 11.0, y: 11.5, z: 0.4 }];
    assert!(!crate::units::pm_air::docked(&mut w.ctx(), u));
    // no tag list: the deck point is the carrier's position at height 1
    w.u(carrier).tags = None;
    w.u(plane).waypoints = vec![Ge3DPoint { x: 10.0, y: 10.0, z: 1.0 }];
    assert!(!crate::units::pm_air::docked(&mut w.ctx(), u));
    w.u(plane).waypoints.clear();
    assert!(crate::units::pm_air::docked(&mut w.ctx(), u));
    for (att, command, clearance) in
        [(1, ACTION_TAXI, true), (2, ACTION_CONTINUE_TO_BRAKE, true), (4, ACTION_BRAKE, false)]
    {
        let p = w.u(plane);
        p.class.air_traffic_type = att;
        p.command = command;
        p.cx.mIsClearanceGranted = clearance;
        assert!(!crate::units::pm_air::docked(&mut w.ctx(), u));
    }
    let p = w.u(plane);
    p.class.air_traffic_type = 4;
    p.cx.mIsClearanceGranted = true;
    p.home = 0;
    assert!(!crate::units::pm_air::docked(&mut w.ctx(), u));
}

#[test]
fn follow_carrier_places_the_plane_along_the_deck() {
    let (mut w, carrier, plane) = deck_world();
    let u = w.view_of(plane);
    crate::units::pm_air::follow_carrier(&mut w.ctx(), u);
    // the C++ statements: the walked distance, the deck's length less it, the carrier's axes at tag 0
    let here = Ge3DPoint { x: 10.5, y: 10.5, z: 0.2 };
    let next = Ge3DPoint { x: 10.2, y: 10.7, z: 0.4 };
    let start = Ge3DPoint { x: 9.0, y: 9.5, z: 0.4 };
    let deck = Ge3DPoint { x: 11.0, y: 11.5, z: 0.4 };
    let distance = start.distance_to(deck) - here.distance_to(next);
    let mut t = at(10.0, 10.0, 0.0, 0.5);
    t.m[0][3] = start.x;
    t.m[1][3] = start.y;
    t.m[2][3] = start.z;
    let p = t.apply_point(Ge3DPoint { x: 0.0, y: distance, z: 0.0 });
    let placed = w.u(plane).location;
    assert_eq!((placed.x(), placed.y(), placed.z()), (p.x, p.y, p.z));
    assert_eq!(w.u(plane).orientation, at(0.0, 0.0, 0.0, 0.5).orientation());
    assert_eq!(w.routed, vec![plane]);
    // an empty or missing list: nothing
    w.u(carrier).tags = Some(Vec::new());
    crate::units::pm_air::follow_carrier(&mut w.ctx(), u);
    w.u(carrier).tags = None;
    crate::units::pm_air::follow_carrier(&mut w.ctx(), u);
    assert_eq!(w.routed.len(), 1);
}

#[test]
fn collision_walk_keeps_its_snapshot_when_a_gate_clears_the_list() {
    let mut w = World::new();
    let source = w.add(ident(), 1.0);
    let a = w.add(ident(), 1.0);
    let b = w.add(ident(), 1.0);
    w.u(source).contacts = vec![b, a, b];
    w.gate_walk = Some((source, Vec::new()));
    let view = w.view_of(source);
    collide_base(&mut w.ctx(), Kind::Land, view);
    assert!(w.u(source).contacts.is_empty());
    assert_eq!(w.gate_walk.unwrap().1, [b, a, b]);
}

#[test]
fn collision_motion_samples_live_fields_and_does_not_cache_contacts() {
    let mut world = crate::World::new();
    let mut unit = crate::world::Unit::new(true);
    let mut class = crate::world::UnitClass::new();
    class.fields.mIsMelee = true;
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mMaxVelocity = 3.;
    unit.unit.mStats = crate::ids::StatsHandle::from_u64(world.register_upgrade(stats));
    unit.complex.mCollisionRadius = 0.75;
    unit.complex.mVelocity = 1.5;
    unit.physical_model.location.m[0][3] = 5.;
    let a = CollisionMotion::from_unit(&world, &unit, Some(&class));
    unit.complex.mVelocity = 0.;
    unit.complex.mCollisionState = 2;
    let b = CollisionMotion::from_unit(&world, &unit, None);
    assert_eq!((a.location.x(), a.radius, a.velocity, a.max_velocity), (5., 0.75, 1.5, 3.));
    assert!(a.melee && !b.melee);
    assert_eq!((b.velocity, b.state), (0., 2));
}

#[test]
fn push_inputs_track_the_last_waypoint_and_directional_relations() {
    let mut world = crate::World::new();
    let mine = crate::ids::PlayerId::new(1).unwrap();
    let theirs = crate::ids::PlayerId::new(2).unwrap();
    let mut player = Box::new(crate::world::Player::new());
    player.rts.mPlayerID = 1;
    player.saved.mEnemies[2] = 1;
    world.set_player(mine, player);
    let mut other = Box::new(crate::world::Player::new());
    other.rts.mPlayerID = 2;
    world.set_player(theirs, other);
    let mut unit = crate::world::Unit::new(true);
    unit.rts.mPlayer = Some(mine);
    unit.waypoints = Some(Box::default());
    unit.waypoints.as_mut().unwrap().add([3., 4., 0.], [0.; 3]);
    let mut other = Box::new(crate::world::Unit::new(true));
    other.rts.mPlayer = Some(theirs);
    let (_, peer) = world.units_mut().insert(other, true);
    let a = PushInputs::read(&world, &unit, None, peer);
    assert!(!a.friendly);
    assert_eq!(a.final_waypoint.unwrap().x, 3.);
    world.player_mut(mine).unwrap().saved.mEnemies[2] = 0;
    unit.waypoints.as_mut().unwrap().add([8., 5., 0.], [0.; 3]);
    let b = PushInputs::read(&world, &unit, None, peer);
    assert!(b.friendly && b.final_waypoint.is_none());
}

#[test]
fn push_axes_are_mutated_together_and_unchanged_zero_keeps_its_sign() {
    let mut w = World::new();
    let obj = w.add(ident(), 0.5);
    let u = w.view_of(obj);
    w.u(obj).cx.mPushVelocityX = 3.;
    w.u(obj).cx.mPushVelocityY = -4.;
    add_push(&mut w.ctx(), u, -2., 1.);
    assert_eq!((w.u(obj).cx.mPushVelocityX, w.u(obj).cx.mPushVelocityY), (1., -3.));
    w.u(obj).cx.mPushVelocityX = -0.;
    clear_push(&mut w.ctx(), u);
    assert_eq!(w.u(obj).cx.mPushVelocityX.to_bits(), (-0.0f32).to_bits());
    assert_eq!(w.u(obj).cx.mPushVelocityY, 0.);
}

#[test]
fn collision_rest_threshold_is_strict_for_mobile_units() {
    let mut cx = EeUnitsComplexUnitFields { mPushVelocityX: -TURN_EPSILON, ..Default::default() };
    assert!(!linear_rest(&cx, 1.));
    assert!(linear_rest(&cx, 0.));
    cx.mPushVelocityX *= 0.5;
    assert!(linear_rest(&cx, 1.));
    cx.mVelocity = 0.5;
    assert!(!linear_rest(&cx, 0.));
}

#[test]
fn step_snapshot_uses_the_selected_model_and_the_live_units_action() {
    use crate::world::unit_class_fields::PhysicsModelHandle;
    let mut world = crate::World::new();
    let mut class = crate::world::UnitClass::new();
    class.links.mPhysicsModel = PhysicsModelHandle::from_raw(ee_units_pm_model(Kind::Naval as i32) as usize);
    let selected = world.unit_classes_mut().insert(crate::ids::ClassId::new(5), class);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mCurrentPhysicsAction = 3;
    let (id, handle) = world.units_mut().insert(unit, false);
    let (kind, input) = StepInputs::for_class(&world, selected, handle).unwrap();
    assert_eq!(kind, Kind::Naval);
    assert_eq!(input.action, 3);
    assert!(input.stationary);
    assert!(StepInputs::for_class(&world, 0, handle).is_none());
    world.units_mut().remove(id);
    assert_eq!(StepInputs::for_class(&world, selected, handle).unwrap().1.action, 0);
}

#[test]
fn collapse_publishes_each_transform_but_only_the_head_schedules_the_gate_parts() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let mut insert = || world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let (head, gate) = insert();
    let (middle, carrier) = insert();
    let (end, tail) = insert();
    world.units_mut().get_mut(head).unwrap().complex.mNextPart = Some(middle);
    world.units_mut().get_mut(middle).unwrap().complex.mPreviousPart = Some(head);
    world.units_mut().get_mut(middle).unwrap().complex.mNextPart = Some(end);
    world.units_mut().get_mut(end).unwrap().complex.mPreviousPart = Some(middle);
    let mut transform = GeTransformation::default();
    transform.m[2][3] = -0.25;
    assert_eq!(UnitStep::new(&mut world, gate, false).collapse(&transform, true), Some([carrier, tail]));
    assert_eq!(UnitStep::new(&mut world, carrier, false).collapse(&transform, true), None);
    for id in [head, middle] {
        assert_eq!(world.units().get(id).unwrap().physical_model.location.m[2][3], -0.25);
    }
    world.units_mut().remove(middle);
    assert_eq!(UnitStep::new(&mut world, gate, false).collapse(&transform, true), None);
}

#[test]
fn boarding_reads_live_carrier_motion_and_applies_the_orientation_to_the_plane() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let mut carrier = Box::new(crate::world::Unit::new(true));
    carrier.complex.mVelocity = 2.125;
    carrier.physical_model.location.m[0][3] = 5.;
    let (id, handle) = world.units_mut().insert(carrier, true);
    let mut plane = Box::new(crate::world::Unit::new(true));
    plane.complex.mHomeBase = Some(id);
    let class = crate::ids::ClassId::new(4);
    plane.unit.mUnitClass = Some(class);
    let receiver = world.unit_classes_mut().insert(class, crate::world::UnitClass::new());
    let (pid, object) = world.units_mut().insert(plane, true);
    let base = HomeBase::read(&world, object);
    assert_eq!((base.carrier, base.location.x(), base.velocity), (handle, 5., 2.125));
    world.units_mut().remove(id);
    assert_eq!(HomeBase::read(&world, object).carrier, 0);
    let orientation = GeOrientation { yaw: 0.5, pitch: 0., roll: 0. };
    assert_eq!(UnitStep::new(&mut world, object, false).orient_on_deck(orientation), receiver);
    assert_eq!(world.units().get(pid).unwrap().complex.mOrientation.yaw, 0.5);
}

#[test]
fn carrier_scaling_keeps_animal_and_plane_altitude_rules_and_steers_without_resetting_bank() {
    use crate::units::step::UnitStep;
    let mut w = crate::World::new();
    let class = crate::ids::ClassId::new(3);
    let mut c = crate::world::UnitClass::new();
    c.fields.mAirTrafficType = 2;
    c.fields.mCruiseAltitude = 10.;
    w.unit_classes_mut().insert(class, c);
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mScale = 4.;
    let mut u = Box::new(crate::world::Unit::new(true));
    u.unit.mStats = crate::ids::StatsHandle::from_u64(w.register_upgrade(stats));
    u.unit.mUnitClass = Some(class);
    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    let (id, obj) = w.units_mut().insert(u, true);
    for (z, animal, expected) in [(5., true, 3.), (-5., false, 2.), (-5., true, 1.), (20., false, 4.)] {
        UnitStep::new(&mut w, obj, false).scale_on_carrier(z, animal);
        assert_eq!(w.units().get(id).unwrap().physical_model.scale, expected);
    }
    let facing = GeOrientation { yaw: 1., pitch: 2., roll: 3. };
    UnitStep::new(&mut w, obj, false).steer(GeOrientation::default(), Some(facing));
    UnitStep::new(&mut w, obj, false).steer(facing, None);
    let cx = &w.units().get(id).unwrap().complex;
    assert_eq!((cx.mOrientation.roll, cx.mAngularVelocity.pitch), (3., 2.));
}
