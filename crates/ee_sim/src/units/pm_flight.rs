//! The projectile's and the missile's steps and the unit's group-aware rates (the world lane, round 2; were
//! Physics Thread/EEPhysicsModel.cpp's `PMProjectileStep0`, `PMProjectileStep2`, `PMMissileAccelerate`,
//! `PMMissileHome`, `PMMissileStep0` and `EEComplexUnit::GetMaxAngularVelocity` .. `GetInverseAngularAcceleration`).
//!
//! The steps gather the flight's inputs from the unit (through [`FlightHost`], each read where the C++ read it), run
//! ee_combat's arithmetic (combat::arc, flight.rs) and write the combat lane's capture records (CBPA, CBPJ, CBPS,
//! CBMA, CBMH: the input's and the output's bytes, `EECombatCapture`) at the C++'s points, before the tile update.

// the C++'s negated tests (NaN goes their way)
#![allow(clippy::neg_cmp_op_on_partial_ord)]

use crate::combat::flight::{
    missile_accelerate, missile_home, projectile_launch, projectile_step, EeCombatFlightIn, EeCombatFlightOut,
};
use crate::combat::{arc, EeCombatArcIn, EeCombatArcOut};
use crate::units::ag_fields::EeUnitsActiveGroupFields;
use crate::units::pm::Rates;
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;

/// The capture tags (`EE_COMBAT_TAG`: the four characters, little-endian).
const TAG_ARC: u32 = u32::from_le_bytes(*b"CBPA");
const TAG_LAUNCH: u32 = u32::from_le_bytes(*b"CBPJ");
const TAG_PROJECTILE_STEP: u32 = u32::from_le_bytes(*b"CBPS");
const TAG_ACCELERATE: u32 = u32::from_le_bytes(*b"CBMA");
const TAG_HOME: u32 = u32::from_le_bytes(*b"CBMH");

/// The unit's reads and writes the steps make (the game's: pm_host.rs).
pub trait FlightHost {
    /// Copy the current position to the initial contact and return the flight time.
    fn begin_flight(&mut self, obj: u64) -> i32;
    /// Save the contact position before reading the launch parameters.
    fn launch_arc(&mut self, obj: u64) -> EeCombatArcIn;
    fn launch_origin(&mut self, obj: u64) -> ([f32; 3], f32);
    fn projectile_motion(&mut self, obj: u64) -> EeCombatFlightIn;
    /// Commit the missile velocity before publishing its flight record.
    fn move_missile(&mut self, obj: u64, target: Option<[f32; 3]>) -> (EeCombatFlightIn, EeCombatFlightOut);
    /// `gWorld.mMap->GetGroundPoint(p, ground)`'s z
    fn ground_z(&mut self, p: [f32; 3]) -> f32;
    /// `EECombatFindDropLocation(unit, NULL, target)`'s target
    fn drop_target(&mut self, obj: u64) -> [f32; 3];
    /// `EEUpdateUnitTile(&matrix, unit, &x, &y)`
    fn update_tile(&mut self, obj: u64, m: &[f32; 16]);
    /// `EECombatCapture(tag, in, out)`: a record of the two byte ranges while the capture runs
    fn capture(&mut self, tag: u32, input: &[u8], output: &[u8]);
}

fn capture<
    H: FlightHost + ?Sized,
    I: crate::combat::captured::CaptureBytes,
    O: crate::combat::captured::CaptureBytes,
>(
    h: &mut H,
    tag: u32,
    input: &I,
    output: &O,
) {
    h.capture(tag, &crate::combat::captured::bytes_of(input), &crate::combat::captured::bytes_of(output));
}

fn position(m: &[f32; 16]) -> [f32; 3] {
    [m[3], m[7], m[11]]
}

/// Meteor speed replaces the launch speeds. For other classes the launcher's
/// speed takes precedence, except at or below the threshold (and for NaN).
pub(super) fn launch_speeds(input: &mut EeCombatArcIn, mut speed: impl FnMut(bool) -> f32) {
    if input.meteor == 0 {
        input.launcher_speed = speed(true);
        if !(input.launcher_speed > 0.001f32) {
            input.own_speed = speed(false);
        }
    }
}

/// `EECombatArc(in)`: the arc and its CBPA record.
fn combat_arc<H: FlightHost + ?Sized>(h: &mut H, input: &EeCombatArcIn) -> EeCombatArcOut {
    let out = arc(input);
    capture(h, TAG_ARC, input, &out);
    out
}

/// `EEPMProjectile::Step0`: the launched projectile on its ballistic arc from the launch point for its flight time so
/// far, nose along the arc (a meteor straight at its top speed, without gravity).
pub fn projectile_step0<H: FlightHost + ?Sized>(h: &mut H, obj: u64) {
    let input = h.launch_arc(obj);
    launch_projectile(h, obj, input);
}

pub(super) fn launch_projectile<H: FlightHost + ?Sized>(h: &mut H, obj: u64, input: EeCombatArcIn) {
    let arc = combat_arc(h, &input);
    let (start, yaw) = h.launch_origin(obj);
    let flight =
        EeCombatFlightIn { start, yaw, move_y: arc.move_y, move_z: arc.move_z, pitch: arc.pitch, ..Default::default() };
    let out = projectile_launch(&flight);
    capture(h, TAG_LAUNCH, &flight, &out);
    h.update_tile(obj, &out.matrix);
}

/// `EEPMProjectile::Step2`: a tick along the heading, the nose pulled down by the class's gravity; only at or below
/// height 0 and above the ground point (read only at or below height 0).
pub fn projectile_step2<H: FlightHost + ?Sized>(h: &mut H, obj: u64) {
    let mut input = h.projectile_motion(obj);
    if !(input.location[11] > 0.0f32) {
        input.ground_read = 1;
        input.ground_z = h.ground_z(position(&input.location));
    }
    let out: EeCombatFlightOut = projectile_step(&input);
    capture(h, TAG_PROJECTILE_STEP, &input, &out);
    if out.moved == 0 {
        return;
    }
    h.update_tile(obj, &out.matrix);
}

fn advance(mut input: EeCombatFlightIn, target: Option<[f32; 3]>) -> (EeCombatFlightIn, EeCombatFlightOut) {
    let out = if let Some(target) = target {
        input.target = target;
        missile_home(&input)
    } else {
        // Boost captures have a zero turn rate.
        input.max_angular = 0.;
        missile_accelerate(&input)
    };
    (input, out)
}

impl crate::units::step::UnitStep<'_> {
    pub(super) fn begin_flight(&mut self) -> i32 {
        let Some(u) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) else { return 0 };
        let m = &u.physical_model.location.m;
        u.complex.mInitialContactLocation = ee_base::math::types::Ge3DPoint::new(m[0][3], m[1][3], m[2][3]);
        u.complex.mFlightTime
    }

    pub(super) fn launch_arc(mut self) -> EeCombatArcIn {
        const UNIT_TYPE_METEOR: u32 = 0x325;
        let time = self.begin_flight();
        let world = &*self.world;
        let Some(u) = self.key.and_then(|id| world.units().get(id)) else { return EeCombatArcIn::default() };
        let class = u.unit.mUnitClass.and_then(|class| world.class(class));
        let meteor = class.is_some_and(|c| c.fields.mUnitType == UNIT_TYPE_METEOR);
        let mut input = EeCombatArcIn {
            flight_time_ms: time,
            gravity: class.map_or(0., |c| c.fields.mAcceleration),
            pitch: u.complex.mOrientation.pitch,
            meteor: meteor.into(),
            ..Default::default()
        };
        if meteor {
            input.max_velocity = rates_in(world, u).linear.max;
        }
        let launch_speed = |launcher: bool| {
            let cid = if launcher { u.complex.mLauncherClass } else { u.unit.mUnitClass }?;
            let ty = world.class(cid)?.fields.mUnitType as usize;
            let owner = world.player(u.rts.mPlayer?)?;
            let upgrade = *owner.objects.upgrades.get(ty)?;
            Some(world.upgrade(upgrade)?.fields.mLaunchSpeed)
        };
        launch_speeds(&mut input, |launcher| launch_speed(launcher).unwrap_or(0.));
        input
    }
    /// Target lookup can reenter simulation. Only read the motion and commit
    /// its resulting velocity here, once the target has been resolved.
    pub(super) fn move_missile(self, seconds: f32, target: Option<[f32; 3]>) -> (EeCombatFlightIn, EeCombatFlightOut) {
        let mut input = EeCombatFlightIn { step: seconds, ..Default::default() };
        let Some(key) = self.key else { return advance(input, target) };
        let unit = self.world.units().get(key).expect("resolved missile");
        input.location = std::array::from_fn(|i| unit.physical_model.location.m[i / 4][i % 4]);
        input.speed = unit.complex.mVelocity;
        let bc = if let Some(stats) = unit.unit.mStats.and_then(|s| self.world.upgrade(s.raw_u64())) {
            input.max_speed = stats.fields.mMaxVelocity;
            input.accel = stats.fields.mAcceleration;
            input.max_angular = stats.fields.mMaxAngularVelocity;
            stats.fields.mBC
        } else {
            0.
        };
        let (input, out) = advance(input, target);
        let unit = self.world.units_mut().get_mut(key).expect("resolved missile");
        crate::units::cu_inline::set_velocity(&mut unit.complex, bc, out.speed);
        (input, out)
    }
}

/// `EEPMMissile::Step0`: boost straight ahead while the flight timer is
/// positive, then turn toward the drop point before each tile update.
pub fn missile_step0<H: FlightHost + ?Sized>(h: &mut H, obj: u64) {
    let time = h.begin_flight(obj);
    launch_missile(h, obj, time);
}

pub(super) fn launch_missile<H: FlightHost + ?Sized>(h: &mut H, obj: u64, time: i32) {
    let (tag, target) = if time > 0 { (TAG_ACCELERATE, None) } else { (TAG_HOME, Some(h.drop_target(obj))) };
    let (input, out) = h.move_missile(obj, target);
    capture(h, tag, &input, &out);
    h.update_tile(obj, &out.matrix);
}

/// Trample distance squared comes from row 79. Before the table loads the model uses 0.5.
pub fn trample_min() -> f32 {
    ee_data::tables::world_entry(ee_data::world_constants::EEWorldConstant::kWorldTrampleMinDistanceSquared as u32)
        .map_or(0.5, |entry| entry.mFloatValue)
}

/// Use one source for both axes, preserving the precomputed inverses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct MotionRates {
    pub linear: Rates,
    pub angular: Rates,
}

impl MotionRates {
    fn from_stats(group: Option<&EeUnitsActiveGroupFields>, stats: &EeUnitsUnitClassUpgradeFields) -> Self {
        if let Some(g) = group.filter(|g| g.mMovesTogether) {
            Self {
                linear: Rates { max: g.mSpeed, accel: g.mAcceleration, inverse_accel: g.mInverseAcceleration },
                angular: Rates {
                    max: g.mTurnSpeed,
                    accel: g.mTurnAcceleration,
                    inverse_accel: g.mInverseTurnAcceleration,
                },
            }
        } else {
            Self {
                linear: Rates {
                    max: stats.mMaxVelocity,
                    accel: stats.mAcceleration,
                    inverse_accel: stats.mInverseAcceleration,
                },
                angular: Rates {
                    max: stats.mMaxAngularVelocity,
                    accel: stats.mAngularAcceleration,
                    inverse_accel: stats.mInverseAngularAcceleration,
                },
            }
        }
    }
}

/// Group membership can change between decisions. Resolve it once per decision.
pub(crate) fn rates_in(w: &crate::World, u: &crate::world::Unit) -> MotionRates {
    let Some(stats) = u.unit.mStats.and_then(|id| w.upgrade(id.raw_u64())) else { return MotionRates::default() };
    let group = u.complex.mActiveGroup.and_then(|id| w.groups().get(id)).map(|g| &g.fields);
    MotionRates::from_stats(group, &stats.fields)
}

pub(super) fn turn_input_in(
    w: &crate::World,
    u: &crate::world::Unit,
    cls: Option<&crate::world::UnitClass>,
    facing: bool,
) -> crate::units::physics::EeUnitsTurnIn {
    let Rates { accel, max, inverse_accel } = rates_in(w, u).angular;
    let class = cls.filter(|_| facing);
    crate::units::physics::EeUnitsTurnIn {
        accel,
        max,
        inverse_accel,
        rate: u.complex.mAngularVelocity.yaw,
        use_facing: u8::from(facing),
        broadside: u8::from(class.is_some_and(|c| c.fields.mFiresBroadside)),
        facing_offset: class.map_or(0., |c| c.fields.mFacingOffset),
        ..Default::default()
    }
}

pub(super) fn speed_input_in(
    w: &crate::World,
    u: &crate::world::Unit,
    cls: Option<&crate::world::UnitClass>,
    helicopter: bool,
) -> crate::units::physics::EeUnitsSpeedIn {
    let Rates { max: max_speed, accel, inverse_accel } = rates_in(w, u).linear;
    let path = u.waypoints.as_deref();
    let waypoints = path.map_or(0, |p| p.len() as i32);
    let path_length = path.filter(|_| waypoints >= 2).and_then(|p| p.path_start()).map_or(0., |(_, len)| len);
    crate::units::physics::EeUnitsSpeedIn {
        speed: u.complex.mVelocity,
        max_speed,
        accel,
        inverse_accel,
        yaw_rate: u.complex.mAngularVelocity.yaw,
        slope_penalty: cls.filter(|_| !helicopter).map_or(0., |c| c.fields.mSlopeSpeedPenalty),
        waypoints,
        path_length,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit whose reads are fields and whose calls are logged.
    #[derive(Default)]
    struct Unit {
        location: [f32; 16],
        contact: Option<[f32; 3]>,
        flight_time: i32,
        gravity: f32,
        orientation: [f32; 3],
        meteor: bool,
        max_velocity: f32,
        launcher: f32,
        own: f32,
        start: [f32; 3],
        tick: f32,
        ground: f32,
        velocity: f32,
        stats: [f32; 3],
        target: [f32; 3],
        log: Vec<String>,
        captures: Vec<(u32, usize, usize)>,
        tile: Option<[f32; 16]>,
    }

    impl FlightHost for Unit {
        fn begin_flight(&mut self, _: u64) -> i32 {
            self.contact = Some(position(&self.location));
            self.flight_time
        }
        fn launch_arc(&mut self, obj: u64) -> EeCombatArcIn {
            let time = self.begin_flight(obj);
            let mut input = EeCombatArcIn {
                flight_time_ms: time,
                gravity: self.gravity,
                pitch: self.orientation[1],
                meteor: self.meteor.into(),
                ..Default::default()
            };
            if self.meteor {
                self.log.push("max_velocity".into());
                input.max_velocity = self.max_velocity;
            }
            launch_speeds(&mut input, |launcher| {
                self.log.push(format!("launch {launcher}"));
                if launcher {
                    self.launcher
                } else {
                    self.own
                }
            });
            input
        }
        fn launch_origin(&mut self, _: u64) -> ([f32; 3], f32) {
            (self.start, self.orientation[0])
        }
        fn projectile_motion(&mut self, _: u64) -> EeCombatFlightIn {
            EeCombatFlightIn {
                location: self.location,
                gravity: self.gravity,
                step: self.tick,
                speed: self.velocity,
                ..Default::default()
            }
        }
        fn move_missile(&mut self, _: u64, target: Option<[f32; 3]>) -> (EeCombatFlightIn, EeCombatFlightOut) {
            let [max_speed, accel, max_angular] = self.stats;
            let (input, out) = advance(
                EeCombatFlightIn {
                    location: self.location,
                    step: self.tick,
                    speed: self.velocity,
                    max_speed,
                    accel,
                    max_angular,
                    ..Default::default()
                },
                target,
            );
            self.log.push(format!("velocity {}", out.speed));
            self.velocity = out.speed;
            (input, out)
        }
        fn ground_z(&mut self, _: [f32; 3]) -> f32 {
            self.log.push("ground".into());
            self.ground
        }
        fn drop_target(&mut self, _: u64) -> [f32; 3] {
            self.log.push("drop".into());
            self.target
        }
        fn update_tile(&mut self, _: u64, m: &[f32; 16]) {
            self.log.push("tile".into());
            self.tile = Some(*m);
        }
        fn capture(&mut self, tag: u32, input: &[u8], output: &[u8]) {
            self.log.push(String::from_utf8_lossy(&tag.to_le_bytes()).into_owned());
            self.captures.push((tag, input.len(), output.len()));
        }
    }

    fn identity_at(x: f32, y: f32, z: f32) -> [f32; 16] {
        [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, y, 0.0, 0.0, 1.0, z, 0.0, 0.0, 0.0, 1.0]
    }

    #[test]
    fn projectile_step0_launches_on_the_arc_of_the_launcher_speed() {
        let mut u = Unit {
            location: identity_at(1.0, 2.0, 3.0),
            flight_time: 500,
            gravity: 9.8,
            orientation: [0.25, 0.5, 0.0],
            launcher: 0.0005,
            own: 20.0,
            start: [10.0, 20.0, 5.0],
            ..Default::default()
        };
        projectile_step0(&mut u, 1);
        assert_eq!(u.contact, Some([1.0, 2.0, 3.0]));
        // the launcher's speed is too small: the projectile's own is read
        assert_eq!(u.log, ["launch true", "launch false", "CBPA", "CBPJ", "tile"]);
        let arc_in = EeCombatArcIn {
            flight_time_ms: 500,
            gravity: 9.8,
            pitch: 0.5,
            own_speed: 20.0,
            launcher_speed: 0.0005,
            ..Default::default()
        };
        let a = arc(&arc_in);
        let expect = projectile_launch(&EeCombatFlightIn {
            start: [10.0, 20.0, 5.0],
            yaw: 0.25,
            move_y: a.move_y,
            move_z: a.move_z,
            pitch: a.pitch,
            ..Default::default()
        });
        assert_eq!(u.tile, Some(expect.matrix));
        assert_eq!(u.captures[0], (TAG_ARC, 28, 12));
        assert_eq!(
            u.captures[1],
            (TAG_LAUNCH, std::mem::size_of::<EeCombatFlightIn>(), std::mem::size_of::<EeCombatFlightOut>())
        );
    }

    #[test]
    fn speed_fallback_keeps_the_launcher_bits_and_queries_own_speed_only_when_needed() {
        for speed in [0.001f32, f32::from_bits(0x7fc01234), 0.002] {
            let mut input = EeCombatArcIn::default();
            let mut reads = Vec::new();
            launch_speeds(&mut input, |launcher| {
                reads.push(launcher);
                if launcher {
                    speed
                } else {
                    20.
                }
            });
            assert_eq!(input.launcher_speed.to_bits(), speed.to_bits());
            if speed > 0.001 {
                assert_eq!(reads, [true]);
                assert_eq!(input.own_speed, 0.);
            } else {
                assert_eq!(reads, [true, false]);
                assert_eq!(input.own_speed, 20.);
            }
        }
    }

    #[test]
    fn a_meteor_reads_its_top_speed_and_no_launch_speed() {
        let mut u = Unit { meteor: true, max_velocity: 30.0, ..Default::default() };
        projectile_step0(&mut u, 1);
        assert_eq!(u.log, ["max_velocity", "CBPA", "CBPJ", "tile"]);
    }

    #[test]
    fn projectile_step2_reads_the_ground_only_at_or_below_height_0() {
        let mut u = Unit { location: identity_at(5.0, 5.0, 2.0), ..Default::default() };
        projectile_step2(&mut u, 1);
        // above height 0: no ground read, no move
        assert_eq!(u.log, ["CBPS"]);
        let mut u = Unit {
            location: identity_at(5.0, 5.0, -1.0),
            ground: -5.0,
            velocity: 10.0,
            tick: 0.1,
            ..Default::default()
        };
        projectile_step2(&mut u, 1);
        assert_eq!(u.log, ["ground", "CBPS", "tile"]);
    }

    #[test]
    fn the_missile_boosts_then_homes() {
        let mut u = Unit {
            location: identity_at(0.0, 0.0, 10.0),
            flight_time: 3,
            tick: 0.1,
            velocity: 1.0,
            stats: [50.0, 20.0, 1.0],
            ..Default::default()
        };
        missile_step0(&mut u, 1);
        assert_eq!(u.contact, Some([0.0, 0.0, 10.0]));
        assert_eq!(u.log, ["velocity 3", "CBMA", "tile"]);
        let mut u = Unit {
            location: identity_at(0.0, 0.0, 10.0),
            target: [5.0, 5.0, 0.0],
            tick: 0.1,
            velocity: 1.0,
            stats: [50.0, 20.0, 1.0],
            ..Default::default()
        };
        missile_step0(&mut u, 1);
        assert_eq!(u.log[0], "drop");
        assert_eq!(&u.log[2..], ["CBMH", "tile"]);
    }

    #[test]
    fn launch_arc_snapshots_contact_and_launch_data_before_capture() {
        use crate::units::step::UnitStep;
        let mut world = crate::World::new();
        let mut u = Box::new(crate::world::Unit::new(true));
        let class = crate::ids::ClassId::new(3);
        let mut record = crate::world::UnitClass::new();
        record.fields.mAcceleration = 2.5;
        record.fields.mUnitType = 0x325;
        world.unit_classes_mut().insert(class, record);
        let mut stats = crate::world::UnitClassUpgrade::new(None);
        stats.fields.mMaxVelocity = 12.;
        u.unit.mStats = crate::ids::StatsHandle::from_u64(world.register_upgrade(stats));
        u.unit.mUnitClass = Some(class);
        u.complex.mFlightTime = -7;
        u.complex.mOrientation.pitch = -0.75;
        u.physical_model.location.m[2][3] = 4.;
        let (id, handle) = world.units_mut().insert(u, true);
        let arc = UnitStep::new(&mut world, handle, false).launch_arc();
        assert_eq!(
            (arc.meteor, arc.max_velocity, arc.gravity, arc.pitch, arc.flight_time_ms),
            (1, 12., 2.5, -0.75, -7)
        );
        assert_eq!(world.units().get(id).unwrap().complex.mInitialContactLocation.z, 4.);
    }

    #[test]
    fn boost_commits_the_velocity_and_upgrade_floor_together() {
        use crate::units::step::UnitStep;
        let mut world = crate::World::new();
        let mut stats = crate::world::UnitClassUpgrade::new(None);
        stats.fields.mAcceleration = 8.;
        stats.fields.mMaxVelocity = 7.;
        stats.fields.mMaxAngularVelocity = 3.;
        stats.fields.mBC = 5.;
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.unit.mStats = crate::ids::StatsHandle::from_u64(world.register_upgrade(stats));
        unit.complex.mVelocity = 1.;
        unit.physical_model.location.m[0][3] = 12.;
        let (id, handle) = world.units_mut().insert(unit, true);
        let (input, out) = UnitStep::new(&mut world, handle, false).move_missile(0.25, None);
        assert_eq!([input.speed, input.location[3], input.max_angular, out.speed], [1., 12., 0., 3.]);
        let u = world.units().get(id).unwrap();
        assert_eq!([u.complex.mVelocity, u.complex.mF21C], [3., 5.]);
        world.units_mut().remove(id);
        let (input, _) = UnitStep::new(&mut world, handle, false).move_missile(0.25, None);
        assert_eq!([input.step, input.speed], [0.25, 0.]);
    }

    #[test]
    fn the_trample_minimum_starts_at_a_half() {
        assert_eq!(trample_min(), 0.5);
    }

    #[test]
    fn rate_snapshot_follows_group_membership_and_missing_stats() {
        let mut world = crate::World::new();
        let mut unit = crate::world::Unit::new(true);
        let mut stats = crate::world::UnitClassUpgrade::new(None);
        stats.fields.mMaxVelocity = 7.;
        stats.fields.mAcceleration = 8.;
        stats.fields.mInverseAcceleration = 9.;
        stats.fields.mAngularAcceleration = 1.;
        stats.fields.mMaxAngularVelocity = 2.;
        stats.fields.mInverseAngularAcceleration = 3.;
        let h = world.register_upgrade(stats);
        unit.unit.mStats = crate::ids::StatsHandle::from_u64(h);
        let mut group = crate::world::Group::default();
        group.fields.mMovesTogether = true;
        group.fields.mSpeed = 10.;
        group.fields.mAcceleration = 11.;
        group.fields.mInverseAcceleration = 12.;
        group.fields.mTurnAcceleration = 4.;
        group.fields.mTurnSpeed = 5.;
        group.fields.mInverseTurnAcceleration = 6.;
        let gid = world.groups_mut().alloc(group);
        unit.complex.mActiveGroup = Some(gid);
        let turn = turn_input_in(&world, &unit, None, false);
        assert_eq!([turn.accel, turn.max, turn.inverse_accel], [4., 5., 6.]);
        let speed = speed_input_in(&world, &unit, None, false);
        assert_eq!([speed.max_speed, speed.accel, speed.inverse_accel], [10., 11., 12.]);
        world.groups_mut().remove(gid).unwrap();
        let turn = turn_input_in(&world, &unit, None, false);
        assert_eq!([turn.accel, turn.max, turn.inverse_accel], [1., 2., 3.]);
        let speed = speed_input_in(&world, &unit, None, false);
        assert_eq!([speed.max_speed, speed.accel, speed.inverse_accel], [7., 8., 9.]);
        world.remove_upgrade(h).unwrap();
        assert_eq!(rates_in(&world, &unit), MotionRates::default());
    }

    #[test]
    fn the_rates_are_the_groups_only_when_it_moves_together() {
        let stats = EeUnitsUnitClassUpgradeFields {
            mMaxVelocity: 1.0,
            mAcceleration: 2.0,
            mInverseAcceleration: 3.0,
            mAngularAcceleration: 4.0,
            mMaxAngularVelocity: 5.0,
            mInverseAngularAcceleration: 6.0,
            ..Default::default()
        };
        let mut group = EeUnitsActiveGroupFields {
            mSpeed: 11.0,
            mAcceleration: 12.0,
            mInverseAcceleration: 13.0,
            mTurnAcceleration: 14.0,
            mTurnSpeed: 15.0,
            mInverseTurnAcceleration: 16.0,
            ..Default::default()
        };
        let solo = MotionRates {
            linear: Rates { max: 1., accel: 2., inverse_accel: 3. },
            angular: Rates { accel: 4., max: 5., inverse_accel: 6. },
        };
        assert_eq!(MotionRates::from_stats(None, &stats), solo);
        assert_eq!(MotionRates::from_stats(Some(&group), &stats), solo);
        group.mMovesTogether = true;
        assert_eq!(
            MotionRates::from_stats(Some(&group), &stats),
            MotionRates {
                linear: Rates { max: 11., accel: 12., inverse_accel: 13. },
                angular: Rates { accel: 14., max: 15., inverse_accel: 16. },
            }
        );
    }
}
