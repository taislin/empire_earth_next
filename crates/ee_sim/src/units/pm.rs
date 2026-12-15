//! The physics models whole in Rust (the physics models' lane, round 1; were `EEPhysicsModel` 0x5543b7..0x556df8 and
//! the twelve `EEPM*` subclasses, Physics Thread/EEPM*.cpp 0x556df8..0x56066d).
//!
//! The models are stateless singletons (`gPhysicsModels[12]`, one per kind; `EEUnitClass::mPhysicsModel` points at
//! one): every value they read or write is the unit's. So the move is the classes' virtual dispatch and their bodies:
//! `Step` (by the unit's physics action, then `AfterStep`), every `Step0`..`Step5`, `Move`, `Collide`, `Push`,
//! `PushMoving`, `ClipStep`, the bobs, the turns, the speed and pitch modes and the displayed pitch and roll, each
//! kind's override chosen as its vtable chose it ([`Kind`]). The C++ `EEPhysicsModel` is one class with its kind and
//! three forwarders (`Step`, `Step0` for EE-SIM's missile sweep, `ComputeRoll` for the classes' death rolls).
//!
//! The unit's plain members are its records (`EeUnitsRtsUnitFields`, `EeUnitsUnitFields`,
//! `EeUnitsComplexUnitFields`, the C++ object's bases): read and written in place through [`EeUnitsPmUnit`]'s
//! pointers, one field at a time, never as a reference held across a host call. Everything else (the location's
//! transformation, the angular velocity and orientation, the path, the goals, the map, the tiles' units, the effects,
//! the class's virtuals) is a [`PmHost`] call, made where the C++ made it. The transformation arithmetic is ee_ge's
//! (the C++'s `Apply`, `SetOrientationYPR`, `Revolve`, the `UM*` tables forward there).
//!
//! Determinism (RUST_PLAN 2.1): the C++'s `f32` statements in their order and association; the random draws
//! (`EEPMBuilding::Step2`'s two) in order; the USST notes of the arithmetic leaves (physics.rs, motion.rs) with the
//! same words, so the capture's digests stay equal.
//!
//! The projectile's and the missile's steps are host calls the game answers in Rust (pm_flight.rs: ee_combat's
//! flight arithmetic and the combat lane's captures CBPJ, CBPS, CBMA, CBMH); the carrier planes' deck walk reads the
//! carrier model's tag points through the host.

// the C++'s statements as written: its negated tests (NaN goes their way), its compound assignments, its constants
#![allow(
    clippy::neg_cmp_op_on_partial_ord,
    clippy::assign_op_pattern,
    clippy::manual_clamp,
    clippy::approx_constant,
    clippy::too_many_arguments,
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::needless_late_init,
    clippy::nonminimal_bool,
    // `c_long` is `i32` on Windows and `i64` on Linux: a cast is needed on one of them
    clippy::unnecessary_cast
)]

use ee_base::math::transform::RotationOrder;
use ee_base::math::types::{Ge2DPoint, Ge3DLine, Ge3DPlane, Ge3DPoint, GeOrientation, GeTransformation, GeVector};
use ee_base::math::um::{floor, um_arccos, um_arctan2};

pub(crate) use crate::units::physics::MotionMode;
use crate::units::physics::{self, EeUnitsPitchIn, EeUnitsSpeedIn, EeUnitsTurnIn};
use crate::units::unit_fields::EeUnitsComplexUnitFields;

/// A physics model's kind (its `gPhysicsModels[]` index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Kind {
    Land,
    Airplane,
    Helicopter,
    Hovercraft,
    Naval,
    SubmergedNaval,
    Projectile,
    Missile,
    Building,
    SeaAnimal,
    AirAnimal,
    Spaceship,
}

impl Kind {
    pub fn from_index(index: i32) -> Option<Kind> {
        MODELS.get(index as usize).copied()
    }

    /// The submarine's bodies (`EEPMSeaAnimal` derives from `EEPMSubmergedNaval`).
    pub(crate) fn is_submerged(self) -> bool {
        matches!(self, Kind::SubmergedNaval | Kind::SeaAnimal)
    }
}

/// A complex unit handle (`EEComplexUnit*`; its `EEUnit` and `RTSUnit` bases at the same address).
#[derive(Clone, Copy, Debug)]
pub struct EeUnitsPmUnit {
    /// the `EEComplexUnit*` (its `EEUnit` and `RTSUnit` bases at the same address)
    pub obj: u64,
}

/// The tick's values (`gPhysics`'s, `gWorld`'s and the unit's globals), read once per call from the C++.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsPmTick {
    /// `mTickSeconds`, `mTicksPerGameSecond`, `GetTickTime()` (the tick in game ms, a float)
    pub tick_seconds: f32,
    pub ticks_per_second: f32,
    pub tick_time: f32,
    /// `mGameTime`
    pub game_time: i32,
    /// `gCollisionPeriod`, `gWorld.mCollisionDetectionFlags`
    pub collision_period: u32,
    pub detection_flags: u32,
    /// `gPhysicsModelsF` (world table entry 79: the trample's minimum squared distance), `kHeightEpsilon`
    pub trample_min: f32,
    pub height_epsilon: f32,
}

/// The carrier and its physical state at one boarding or speed decision.
#[derive(Default)]
pub struct HomeBase {
    pub carrier: u64,
    pub location: GeTransformation,
    pub velocity: f32,
}

impl HomeBase {
    pub(super) fn read(world: &crate::World, unit: u64) -> Self {
        let carrier = world
            .units()
            .get_by_handle(unit)
            .and_then(|u| u.complex.mHomeBase)
            .and_then(|home| world.units().get(home));
        carrier.map_or_else(Self::default, |u| Self {
            carrier: u.as_handle(),
            location: u.physical_model.location,
            velocity: u.complex.mVelocity,
        })
    }
}

/// A unit class's values the models read (`EEUnitClass`'s getters and members; the three effects: set or not).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsPmClass {
    pub category: u32,
    pub unit_type: u32,
    pub air_traffic_type: i32,
    pub tile_size: i32,
    pub pitches_with_terrain: u8,
    pub rolls_with_terrain: u8,
    pub fires_broadside: u8,
    pub is_melee: u8,
    pub has_splash_effect: u8,
    pub has_death_effect: u8,
    pub has_shell_hole_effect: u8,
    /// `GetCruiseAltitude()`, `mSlopeSpeedPenalty`, `GetBobPitch()`, `GetBobHeight()`, `GetScale()`, `mMaxVelocity`
    /// (`GetMaxVelocity()`), `mMaxRoll`, `mInnerCollisionSphere`, `GetFacingOffset()`, `GetAngularAcceleration()`,
    /// `GetMaxAngularVelocity()`
    pub cruise_altitude: f32,
    pub slope_penalty: f32,
    pub bob_pitch: f32,
    pub bob_height: f32,
    pub scale: f32,
    pub max_velocity: f32,
    pub max_roll: f32,
    pub inner_collision_sphere: f32,
    pub facing_offset: f32,
    pub angular_acceleration: f32,
    pub max_angular_velocity: f32,
}

/// A unit's statistics (`mStats`: `EEUnitClassUpgrade`'s getters).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsPmStats {
    pub max_velocity: f32,
    pub acceleration: f32,
    pub angular_acceleration: f32,
    pub max_angular_velocity: f32,
    pub scale: f32,
}

/// A tile's values (`RTSTile`'s; zeros for no tile).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsPmTile {
    pub terrain_type: i32,
    pub ai_value: i8,
    pub height: f32,
}

/// Steady turns use individual statistics, even in a group moving together.
#[derive(Clone, Copy, Debug, Default)]
pub struct SteadyTurnInputs {
    pub accel: f32,
    pub max: f32,
    pub rate: f32,
    pub order: u32,
    pub command: u32,
    pub location: GeTransformation,
}

/// Values used to decide how two contacting units push one another.
/// Sample each contact independently, after gate and citizen callbacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct CollisionMotion {
    pub location: GeTransformation,
    pub radius: f32,
    pub velocity: f32,
    pub state: u16,
    pub immune_until: u32,
    pub max_velocity: f32,
    pub melee: bool,
    pub goal_kind: u8,
}

/// A push can stop the mover at its final waypoint. Resolve the contact
/// relationship and path together with the mover, after gate callbacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct PushInputs {
    pub motion: CollisionMotion,
    pub final_waypoint: Option<Ge3DPoint>,
    pub friendly: bool,
}

impl PushInputs {
    pub(super) fn read(
        world: &crate::World,
        unit: &crate::world::Unit,
        class: Option<&crate::world::UnitClass>,
        other: u64,
    ) -> Self {
        let mine = unit.rts.mPlayer;
        let theirs = crate::units::rec::unit_in(world, other).and_then(|u| u.rts.mPlayer);
        let friendly = mine == theirs
            || mine
                .and_then(|id| world.player(id))
                .zip(theirs.and_then(|id| world.player(id)))
                .is_some_and(|(me, them)| me.saved.mEnemies.get(them.raw_id() as usize) == Some(&0));
        let final_waypoint = unit
            .waypoints
            .as_deref()
            .filter(|p| p.len() == 1)
            .and_then(|p| p.path_start())
            .map(|([x, y, z], _)| Ge3DPoint::new(x, y, z));
        Self { motion: CollisionMotion::from_unit(world, unit, class), final_waypoint, friendly }
    }
}

/// Velocity and acceleration limits along a linear or angular axis.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rates {
    pub accel: f32,
    pub max: f32,
    pub inverse_accel: f32,
}

/// Sample speed, group limits and class modifiers together for a movement decision.
/// A callback may change the active group before the next decision.
#[derive(Clone, Copy, Debug, Default)]
pub struct MotionSample {
    pub speed: f32,
    pub linear: Rates,
    pub angular: Rates,
    pub pitches: bool,
    pub rolls: bool,
    pub max_roll: f32,
    pub slope_penalty: f32,
}

impl MotionSample {
    pub(super) fn read(
        world: &crate::World,
        unit: &crate::world::Unit,
        class: Option<&crate::world::UnitClass>,
    ) -> Self {
        let rates = crate::units::pm_flight::rates_in(world, unit);
        Self {
            speed: unit.complex.mVelocity,
            linear: rates.linear,
            angular: rates.angular,
            pitches: class.is_some_and(|class| class.fields.mPitchesWithTerrain),
            rolls: class.is_some_and(|class| class.fields.mRollsWithTerrain),
            max_roll: class.map_or(0., |class| class.fields.mMaxRoll),
            slope_penalty: class.map_or(0., |class| class.fields.mSlopeSpeedPenalty),
        }
    }
}

impl CollisionMotion {
    pub(super) fn from_unit(w: &crate::World, u: &crate::world::Unit, cls: Option<&crate::world::UnitClass>) -> Self {
        let cx = &u.complex;
        let max_velocity = crate::units::pm_flight::rates_in(w, u).linear.max;
        Self {
            location: u.physical_model.location,
            radius: cx.mCollisionRadius,
            velocity: cx.mVelocity,
            state: cx.mCollisionState,
            immune_until: cx.mPushImmuneUntil,
            max_velocity,
            melee: cls.is_some_and(|c| c.fields.mIsMelee),
            goal_kind: cx.mGoalState.map_or(0, |id| crate::units::goal_obj::goal_kind_at_in(w, id.to_raw() as usize)),
        }
    }
}

/// Dispatch-only facts, sampled before a step begins. A moving step or
/// any bob callback invalidates the initial collision state.
#[derive(Clone, Copy, Debug, Default)]
pub struct StepInputs {
    pub action: u32,
    pub stationary: bool,
    pub alive: bool,
    pub after_step_pending: bool,
}

impl StepInputs {
    /// Class dispatch can specify an override. Resolve that exact class in the
    /// same world as the unit and leave the unit's own class untouched.
    pub(super) fn for_class(world: &crate::World, class: u64, unit: u64) -> Option<(Kind, Self)> {
        let model = world.unit_classes().by_handle(class)?.links.mPhysicsModel.raw();
        let kind = Kind::from_index(model_kind_of_raw(model)?)?;
        let input = crate::units::rec::unit_in(world, unit).map(Self::from_unit).unwrap_or_default();
        Some((kind, input))
    }

    pub(super) fn from_unit(u: &crate::world::Unit) -> Self {
        let cx = &u.complex;
        let action = cx.mCurrentPhysicsAction;
        Self {
            action,
            stationary: action == 3 && cx.mVelocity == 0. && cx.mAngularVelocity.yaw == 0.,
            alive: u.unit.mHitPoints > 0,
            after_step_pending: cx.mRoll != 0.
                || cx.mCollisionResolutionCount != 0.
                || (cx.mIsCollidable != 0 && !u.contacts().is_empty()),
        }
    }
}

/// The C++ the models call. Units are `EEComplexUnit*` (`obj`), plain units `EEUnit*`, tiles `RTSTile*`, nodes the
/// lists' node pointers (walked live, as the C++ walked them).
pub trait PmHost {
    /// Read the original pose and class, then draw from the owning session
    /// outside the unit borrow. Returns the proposed pose and gate flag.
    fn collapse_pose(&mut self, obj: u64, step: f32, epsilon: f32) -> (GeTransformation, bool);
    /// the capture runs (the USST notes)
    fn noting(&mut self) -> bool;
    fn note(&mut self, kind: u32, id: u32, words: &[u32]);
    fn view(&mut self, obj: u64) -> EeUnitsPmUnit;
    fn with_cx(&mut self, obj: u64, f: &mut dyn FnMut(&EeUnitsComplexUnitFields));
    fn with_cx_mut(&mut self, obj: u64, f: &mut dyn FnMut(&mut EeUnitsComplexUnitFields));
    fn step_inputs(&mut self, obj: u64) -> StepInputs {
        let mut action = 0;
        let mut speed = 0.;
        self.with_cx(obj, &mut |cx| {
            action = cx.mCurrentPhysicsAction;
            speed = cx.mVelocity;
        });
        StepInputs {
            action,
            stationary: action == 3 && speed == 0. && self.angular_velocity(obj).yaw == 0.,
            alive: action <= 5 || self.hit_points(obj) > 0,
            // Hosts without a combined read check contacts in after_step.
            after_step_pending: true,
        }
    }
    /// `(mUnitID, mTileX, mTileY)` from `RTSUnit`.
    fn rts_summary(&mut self, obj: u64) -> (u32, i32, i32);
    /// `mHitPoints` from `EEUnit`.
    fn hit_points(&mut self, obj: u64) -> i64;
    fn class(&mut self, obj: u64) -> EeUnitsPmClass;
    fn stats(&mut self, obj: u64) -> EeUnitsPmStats;
    /// `mPhysicalModel.GetLocation()`
    fn location(&mut self, obj: u64) -> GeTransformation;
    /// `SetTransformation(t, true)`
    fn set_transformation(&mut self, obj: u64, t: &GeTransformation);
    /// `SetTransformation(mPhysicalModel.GetLocation(), true)`
    fn refresh_transformation(&mut self, obj: u64);
    /// `mPhysicalModel.SetLocation(t)`
    fn set_location(&mut self, obj: u64, t: &GeTransformation);
    /// `SetLocation(point, true)`
    fn set_location_point(&mut self, obj: u64, p: Ge3DPoint);
    /// `SetLocationXY(x, y, true)`
    fn set_location_xy(&mut self, obj: u64, x: f32, y: f32);
    /// `EEUpdateUnitTile(&t, unit, ...)`
    fn update_tile(&mut self, obj: u64, t: &GeTransformation);
    /// `mPhysicalModel.SetScale(s)`
    fn carrier_scale(&mut self, obj: u64, z: f32, animal: bool);
    fn angular_velocity(&mut self, obj: u64) -> GeOrientation;
    fn steer(&mut self, obj: u64, rate: GeOrientation, facing: Option<GeOrientation>);
    fn orientation(&mut self, obj: u64) -> GeOrientation;
    fn set_orientation(&mut self, obj: u64, o: GeOrientation);
    fn motion(&mut self, obj: u64) -> MotionSample;
    fn steady_turn_inputs(&mut self, obj: u64) -> SteadyTurnInputs {
        let stats = self.stats(obj);
        let rate = self.angular_velocity(obj).yaw;
        let mut order = 0;
        self.with_cx(obj, &mut |cx| order = cx.mCurrentPhysicsOrder);
        SteadyTurnInputs {
            accel: stats.angular_acceleration,
            max: stats.max_angular_velocity,
            rate,
            order,
            command: self.command_type(obj),
            location: self.location(obj),
        }
    }
    /// The instantaneous inputs for one turn. The tick and target come from the caller.
    fn turn_input(&mut self, obj: u64, facing: bool) -> EeUnitsTurnIn {
        let Rates { accel, max, inverse_accel } = self.motion(obj).angular;
        let rate = self.angular_velocity(obj).yaw;
        let class = self.class(obj);
        EeUnitsTurnIn {
            accel,
            max,
            inverse_accel,
            rate,
            use_facing: u8::from(facing),
            broadside: u8::from(facing && class.fires_broadside != 0),
            facing_offset: if facing { class.facing_offset } else { 0. },
            ..Default::default()
        }
    }
    /// Motion and waypoint inputs, before a terrain query can re-enter the host.
    fn speed_input(&mut self, obj: u64, helicopter: bool) -> EeUnitsSpeedIn {
        let motion = self.motion(obj);
        let mut i = EeUnitsSpeedIn {
            speed: motion.speed,
            max_speed: motion.linear.max,
            accel: motion.linear.accel,
            inverse_accel: motion.linear.inverse_accel,
            yaw_rate: self.angular_velocity(obj).yaw,
            slope_penalty: if helicopter { 0. } else { motion.slope_penalty },
            waypoints: self.waypoint_count(obj),
            ..Default::default()
        };
        if i.waypoints >= 2 {
            self.path_length(obj, &mut i.path_length);
        }
        i
    }
    /// The beginning and destination of a single movement leg.
    fn waypoint_leg(&mut self, obj: u64) -> Option<(GeTransformation, Ge3DPoint)> {
        let t = self.location(obj);
        self.next_waypoint(obj).map(|target| (t, target))
    }
    /// `mWaypoints.size()`
    fn waypoint_count(&mut self, obj: u64) -> i32;
    fn next_waypoint(&mut self, obj: u64) -> Option<Ge3DPoint>;
    /// `mWaypoints.begin()->mLocation.GetZ()`
    fn first_waypoint_z(&mut self, obj: u64) -> f32;
    /// `GetPathLength(io)`
    fn path_length(&mut self, obj: u64, io: &mut f32);
    /// `GetPathStart(out, length)`'s point
    fn path_start(&mut self, obj: u64) -> Ge3DPoint;
    /// `mCommand ? mCommand->mType : 0`
    fn command_type(&mut self, obj: u64) -> u32;
    /// `GetModel()->GetNumParts()`, `GetModel()->mFrameTimes[animation]`
    fn model_parts(&mut self, obj: u64) -> i32;
    fn frame_time(&mut self, obj: u64, animation: u32) -> u32;
    /// `mTile`
    fn tile_of(&mut self, obj: u64) -> u64;
    /// `mGoalState ? mGoalState->mKind : 0`
    fn goal_kind(&mut self, obj: u64) -> u8;
    /// `EEAttackUnitCast(goal) ? GetAttackTarget() : 0` (an `EEUnit*`), `EEHealGoalCast(goal) ? GetHealTarget() : 0`,
    /// `EECastCalamityGoalCast(goal) != 0`
    fn attack_target(&mut self, obj: u64) -> u64;
    fn heal_target(&mut self, obj: u64) -> u64;
    fn is_cast_goal(&mut self, obj: u64) -> bool;
    /// `mGoalState->GetGoalLocation(out)`, the cast goal's `GetCalamityTargetLocation(out)` (out from zeros)
    fn goal_location(&mut self, obj: u64) -> Ge3DPoint;
    fn calamity_target_location(&mut self, obj: u64) -> Ge3DPoint;
    /// `EEGoalHasLocation(goal)`, with `EELocationGoalYaw(goal)`
    fn goal_facing(&mut self, obj: u64, yaw: &mut f32) -> bool;
    /// the gather goal's `GetGatherResource()` (an `EEUnit*`), the build goal's `GetBuildTarget()`
    fn gather_resource(&mut self, obj: u64) -> u64;
    fn build_target(&mut self, obj: u64) -> u64;
    /// an `EEUnit*`'s `mResourceType`, `mComplexUnit`, tile, class category, class `FliesOver()`
    fn resource_type(&mut self, unit: u64) -> u32;
    fn unit_complex(&mut self, unit: u64) -> u64;
    fn unit_tile(&mut self, unit: u64) -> (i32, i32);
    fn unit_category(&mut self, unit: u64) -> u32;
    fn flies_over(&mut self, unit: u64) -> bool;
    /// the class's `HasArrived(unit, distance)`, the unit's `IsSwimming()`, `PlaceOnGround(p)`, the class's
    /// `GetHeightAt(unit, p)`
    fn has_arrived(&mut self, obj: u64, distance: f32) -> bool;
    fn is_swimming(&mut self, obj: u64) -> bool;
    fn place_on_ground(&mut self, obj: u64, p: Ge3DPoint);
    fn height_at(&mut self, obj: u64, p: Ge3DPoint) -> f32;
    fn set_animation(&mut self, obj: u64, a: i32, b: i32, paused: bool);
    /// `SetBlockingUnit(unit)` (0: none)
    fn set_blocking_unit(&mut self, obj: u64, blocker: u64);
    fn clear_goal_queue(&mut self, obj: u64);
    fn start_action(&mut self, obj: u64, action: i32);
    /// `mUnitClass->ActionChanged(unit)`
    fn action_changed(&mut self, obj: u64);
    /// `EECanStandOn(EETileCoordinate(x, y), unit)`
    fn can_stand_on(&mut self, obj: u64, x: i32, y: i32) -> bool;
    fn push_inputs(&mut self, obj: u64, other: u64) -> PushInputs;
    /// the trample's damage: `EECombatComputeDamage(kDamageTrample, ...)` and `TakeHit`
    fn trample(&mut self, obj: u64, other: u64);
    fn collision_motion(&mut self, obj: u64) -> CollisionMotion {
        let mut input = CollisionMotion::default();
        self.with_cx(obj, &mut |cx| {
            input.radius = cx.mCollisionRadius;
            input.velocity = cx.mVelocity;
            input.state = cx.mCollisionState;
            input.immune_until = cx.mPushImmuneUntil;
        });
        input.location = self.location(obj);
        input.max_velocity = self.motion(obj).linear.max;
        input.melee = self.class(obj).is_melee != 0;
        input.goal_kind = self.goal_kind(obj);
        input
    }
    fn collision_at_rest(&mut self, obj: u64) -> bool {
        let class = self.class(obj);
        let mut stopped = false;
        self.with_cx(obj, &mut |cx| stopped = linear_rest(cx, class.max_velocity));
        stopped
            && self.angular_velocity(obj).yaw == 0.
            && !(class.is_melee != 0 && self.goal_kind(obj) == GOAL_ATTACK_UNIT)
    }
    fn idle_shuffle(&mut self, obj: u64) -> bool {
        let mut shuffle = false;
        if self.command_type(obj) == ACTION_IDLE {
            self.with_cx(obj, &mut |cx| shuffle = cx.mAnimation == 0xd);
        }
        shuffle
    }
    /// The live implementation reads the unit's location and push velocities
    /// together with its current store record. Keep trace inputs separate from
    /// the values selected by the mirror.
    fn push_motion(
        &mut self,
        unit: u64,
        speed: f32,
        tick: &EeUnitsPmTick,
    ) -> (crate::units::motion::EeUnitsPushIn, crate::units::motion::EeUnitsPush);
    /// Apply the stored roll decay, returning the actual value written for tracing.
    fn level_roll(&mut self, unit: u64, before: f32, elapsed: f32) -> f32;
    /// Contact handles in prepend order, detached from the world before collision callbacks.
    fn contact_snapshot(&mut self, obj: u64) -> Vec<u64>;
    /// Snapshot the roll and the collision predicates before any collision callback.
    fn after_step_inputs(&mut self, obj: u64) -> (f32, bool, bool) {
        let mut state = (0., false, false);
        self.with_cx(obj, &mut |cx| state = (cx.mRoll, cx.mIsCollidable != 0, cx.mCollisionResolutionCount != 0.));
        state.2 |= state.1 && self.contact_count(obj) > 0;
        state
    }
    fn contact_count(&mut self, obj: u64) -> i32;
    /// 0: not a gate, 1: a gate the unit collides with, 2: a closed gate (`EEUCGate` and command not 0x3a99)
    fn contact_gate(&mut self, obj: u64) -> i32;
    /// `gWorld.mMap->GetTile(x, y)` (an `RTSTile*`, 0: off the map)
    fn tile(&mut self, x: i32, y: i32) -> u64;
    fn tile_info(&mut self, tile: u64) -> EeUnitsPmTile;
    /// a tile's `mUnits`: its head node, a node's next and `EEUnit*`
    fn tile_units(&mut self, tile: u64) -> Vec<u64>;
    fn is_edge_tile(&mut self, x: i32, y: i32) -> bool;
    /// the class's `CanMoveOnTerrain(unit, terrain)`
    fn can_move_on_terrain(&mut self, obj: u64, terrain: i32) -> bool;
    /// `unit->IsPassableBy(obj)`; `unit->mUnitClass->IsLandBuilding() && !unit->mComplexUnit->mIsBuilt`
    fn passable_by(&mut self, unit: u64, obj: u64) -> bool;
    fn unbuilt_land_building(&mut self, unit: u64) -> bool;
    /// the map's `GetGroundPoint`, `GetTerrainPitch`, `GetTerrainRoll`; the terrain mesh's left, right, front and back
    /// planes; the mesh height at a point (0 off the mesh's tiles: `GetIsValidTile` of the floors)
    fn ground_point(&mut self, p: Ge3DPoint) -> Ge3DPoint;
    fn terrain_pitch(&mut self, t: &GeTransformation) -> f32;
    fn terrain_roll(&mut self, t: &GeTransformation) -> f32;
    fn edge_planes(&mut self) -> [Ge3DPlane; 4];
    fn mesh_ground(&mut self, x: f32, y: f32) -> f32;
    /// `EEAdjustDiveDepth(unit, io)`
    fn adjust_dive_depth(&mut self, obj: u64, io: &mut Ge3DPoint);
    /// the class's splash effect placed at p, its death effect on the unit, `EEPlaceImpactDecal`, land effects
    fn splash(&mut self, obj: u64, p: Ge3DPoint);
    fn death_effect(&mut self, obj: u64);
    fn impact_decal(&mut self, obj: u64, p: Ge3DPoint);
    /// Record the arrival flag before emitting any ripple at a surface crossing.
    fn record_arrival(&mut self, obj: u64, arrived: bool, ripple: Option<Ge3DPoint>);
    /// the carrier plane's deck walk (pm_air.rs `docked`, `follow_carrier`): `mHomeBase`; the carrier model's tag
    /// points of its animation (`GetModel()->mTagPoints[mAnimation]`): their count (-1: no list) and point `index` at
    /// the carrier's frame in its location scaled by its stats (`EETagPointList::Scale`, `GetPoint`); the class's
    /// `RouteDockWaypoint(unit)`
    fn home_base(&mut self, obj: u64) -> HomeBase;
    fn carrier_tag_count(&mut self, carrier: u64) -> i32;
    fn carrier_tag(&mut self, carrier: u64, index: i32) -> Ge3DPoint;
    fn route_dock_waypoint(&mut self, obj: u64, orientation: GeOrientation);
    /// Publish a collapse transform and select any gate parts to step next.
    fn collapse(&mut self, obj: u64, transform: &GeTransformation, gate: bool) -> Option<[u64; 2]>;
    /// `EEPMProjectile::Step0`, `Step2`, `EEPMMissile::Step0` (C++: ee_combat's flight arithmetic and captures)
    fn projectile_step0(&mut self, obj: u64);
    fn projectile_step2(&mut self, obj: u64);
    fn missile_step0(&mut self, obj: u64);
}

// ---- the records, read and written via PmHost

pub(crate) fn read_cx<R: Default>(
    c: &mut Ctx,
    u: EeUnitsPmUnit,
    mut f: impl FnMut(&EeUnitsComplexUnitFields) -> R,
) -> R {
    let mut out = R::default();
    c.h.with_cx(u.obj, &mut |cx| out = f(cx));
    out
}

pub(crate) fn write_cx(c: &mut Ctx, u: EeUnitsPmUnit, mut f: impl FnMut(&mut EeUnitsComplexUnitFields)) {
    c.h.with_cx_mut(u.obj, &mut f);
}

macro_rules! rd {
    ($c:expr, $u:expr, $f:ident) => {
        crate::units::pm::read_cx($c, $u, |cx| cx.$f)
    };
}
macro_rules! wr {
    ($c:expr, $u:expr, $f:ident, $v:expr) => {{
        let value = $v;
        crate::units::pm::write_cx($c, $u, |cx| cx.$f = value);
    }};
}
/// a `bool` member read as its byte (a byte other than 0 or 1 is a C++ `true`)
macro_rules! rb {
    ($c:expr, $u:expr, $f:ident) => {
        crate::units::pm::read_cx($c, $u, |cx| cx.$f)
    };
}
pub(crate) use {rb, rd, wr};

pub(crate) fn hit_points(c: &mut Ctx, u: EeUnitsPmUnit) -> i64 {
    c.h.hit_points(u.obj)
}

pub(crate) fn tile_x(c: &mut Ctx, u: EeUnitsPmUnit) -> i32 {
    c.h.rts_summary(u.obj).1
}

pub(crate) fn tile_y(c: &mut Ctx, u: EeUnitsPmUnit) -> i32 {
    c.h.rts_summary(u.obj).2
}

pub(crate) fn unit_id(c: &mut Ctx, u: EeUnitsPmUnit) -> u32 {
    c.h.rts_summary(u.obj).0
}

/// The rest threshold uses the base class speed, independent of group travel speed.
pub(super) fn linear_rest(cx: &EeUnitsComplexUnitFields, class_speed: f32) -> bool {
    cx.mVelocity == 0.
        && (class_speed <= 0. || (um_abs(cx.mPushVelocityX) < TURN_EPSILON && um_abs(cx.mPushVelocityY) < TURN_EPSILON))
}

/// Apply both axes in the same mutable borrow. The source values are read
/// at write time, including any changes from an earlier callback.
pub(crate) fn add_push(c: &mut Ctx, u: EeUnitsPmUnit, dx: f32, dy: f32) {
    write_cx(c, u, |cx| {
        cx.mPushVelocityX += dx;
        cx.mPushVelocityY += dy;
    });
}

pub(crate) fn clear_push(c: &mut Ctx, u: EeUnitsPmUnit) {
    write_cx(c, u, |cx| {
        // An unchanged negative zero keeps its original sign bit.
        if cx.mPushVelocityX != 0. {
            cx.mPushVelocityX = 0.;
        }
        if cx.mPushVelocityY != 0. {
            cx.mPushVelocityY = 0.;
        }
    });
}

fn nudge_stationary(c: &mut Ctx, u: EeUnitsPmUnit) {
    write_cx(c, u, |cx| {
        if um_abs(cx.mPushVelocityX) < TURN_EPSILON && um_abs(cx.mPushVelocityY) < TURN_EPSILON {
            cx.mPushVelocityX = TURN_EPSILON;
            cx.mPushVelocityY = TURN_EPSILON;
        }
    });
}

/// `SetVelocity` (written only when it differs: the same value either way)
pub(crate) fn set_velocity(c: &mut Ctx, u: EeUnitsPmUnit, v: f32) {
    write_cx(c, u, |cx| {
        if v != cx.mVelocity {
            cx.mVelocity = v;
        }
    });
}

// ---- the constants, as the C++ spells them

pub(crate) const PI: f32 = 3.141_592_7;
pub(crate) const TWO_PI: f32 = 6.283_185_5;
pub(crate) const HALF_PI: f32 = 1.570_796_4;
/// `kPMTurnEpsilon`, `kPMEdgeOffset`, `kPMFiveDegrees`, `kPMMinimumSpeed`, `kPMContactWindow`
pub(crate) const TURN_EPSILON: f32 = 0.001;
const EDGE_OFFSET: f32 = 0.001;
pub(crate) const FIVE_DEGREES: f32 = 0.087_266_47;
pub(crate) const MINIMUM_SPEED: f32 = 1.0;
pub(crate) const CONTACT_WINDOW: f32 = 0.25;
/// `kMoveDistance` (motion.rs's push past the move distance: the USST note's word)
const MOVE_DISTANCE: f32 = 0.03;

pub(crate) const GOAL_ATTACK_UNIT: u8 = 2;
pub(crate) const GOAL_BUILD_REPAIR: u8 = 4;
pub(crate) const GOAL_GATHER: u8 = 6;
pub(crate) const RESOURCE_WOOD: u32 = 3;
pub(crate) const ACTION_TAXI: u32 = 1002;
pub(crate) const ACTION_DESCEND: u32 = 1012;
pub(crate) const ACTION_CONTINUE_TO_DESCEND: u32 = 1013;
pub(crate) const ACTION_BRAKE: u32 = 1014;
pub(crate) const ACTION_CONTINUE_TO_BRAKE: u32 = 1015;
pub(crate) const ACTION_FIND_NEW_RESOURCE: i32 = 4006;
pub(crate) const ACTION_IDLE: u32 = 5000;
pub(crate) const ACTION_FADING_OUT_IN_SPACE: u32 = 6009;
pub(crate) const CATEGORY_SUBMERGED_NAVAL: u32 = 0xa;
pub(crate) const CATEGORY_SEA_ANIMAL: u32 = 0x1b;
pub(crate) const CATEGORY_GATE: u32 = 0x19;
pub(crate) const CATEGORY_PLANET_SPACESHIP: u32 = 0x22;
pub(crate) const TERRAIN_SPACE: i32 = 12;
pub(crate) const UNIT_TYPE_AIRPORT: u32 = 0x42;
pub(crate) const UNIT_TYPE_SP15_CAPITAL_SHIP: u32 = 0x2da;
pub(crate) const UNIT_TYPE_CAPITAL_SHIP_YAMATO: u32 = 0x33c;

/// The USST kinds of the arithmetic leaves (ee/EEUnitStore.h `EEUnitStateKind`).
const NOTE_ROLL: u32 = 3;
const NOTE_PUSH: u32 = 4;
const NOTE_TURN: u32 = 5;
const NOTE_SPIN_DOWN: u32 = 6;
const NOTE_STEADY_TURN: u32 = 7;
const NOTE_ACCELERATE: u32 = 8;
const NOTE_SPEED_MODE: u32 = 9;
const NOTE_PITCH_MODE: u32 = 10;
const NOTE_APPROACH_PITCH: u32 = 11;

pub(crate) fn um_abs(v: f32) -> f32 {
    if v < 0.0 {
        -v
    } else {
        v
    }
}

fn bits(v: f32) -> u32 {
    v.to_bits()
}

/// The forward vector a transformation points (`Apply(GEVector(0, 1, 0))`).
pub(crate) fn forward(t: &GeTransformation) -> GeVector {
    t.apply_vector(GeVector { x: 0.0, y: 1.0, z: 0.0 })
}

/// `UMArcTan2(-forward.x, forward.y)`: the heading.
pub(crate) fn heading(t: &GeTransformation) -> f32 {
    let r = forward(t);
    um_arctan2(-r.x, r.y)
}

pub(crate) fn position(t: &GeTransformation) -> Ge3DPoint {
    Ge3DPoint { x: t.x(), y: t.y(), z: t.z() }
}

pub(crate) fn set_position(t: &mut GeTransformation, p: Ge3DPoint) {
    t.m[0][3] = p.x;
    t.m[1][3] = p.y;
    t.m[2][3] = p.z;
}

pub(crate) fn ypr(t: &mut GeTransformation, yaw: f32, pitch: f32, roll: f32) {
    t.set_orientation(RotationOrder::Ypr, yaw, pitch, roll);
}

/// A rotation alone: `SetOrientationYPR`, the position 0, the bottom row (0, 0, 0, 1).
pub(crate) fn rotation(yaw: f32, pitch: f32, roll: f32) -> GeTransformation {
    let mut t = GeTransformation::default();
    ypr(&mut t, yaw, pitch, roll);
    t.m[0][3] = 0.0;
    t.m[1][3] = 0.0;
    t.m[2][3] = 0.0;
    t.m[3] = [0.0, 0.0, 0.0, 1.0];
    t
}

pub(crate) fn add(p: Ge3DPoint, v: GeVector) -> Ge3DPoint {
    Ge3DPoint { x: p.x + v.x, y: p.y + v.y, z: p.z + v.z }
}

/// `GEVector(0, y, 0)`
pub(crate) fn fwd(y: f32) -> GeVector {
    GeVector { x: 0.0, y, z: 0.0 }
}

/// The xy distance of the waypoint steps (`(float)sqrt(dx * dx + dy * dy)`, under 0.05 none).
pub(crate) fn flat_distance(target: Ge3DPoint, from: Ge3DPoint) -> f32 {
    let d = (target.x - from.x) * (target.x - from.x) + (target.y - from.y) * (target.y - from.y);
    let d = d.sqrt();
    if d < 0.05 {
        0.0
    } else {
        d
    }
}

/// One call's context: the host and the tick's values.
pub struct Ctx<'a> {
    pub h: &'a mut dyn PmHost,
    pub t: EeUnitsPmTick,
}

impl Ctx<'_> {
    pub(crate) fn note(&mut self, kind: u32, u: EeUnitsPmUnit, words: &[u32]) {
        if self.h.noting() {
            let id = unit_id(self, u);
            self.h.note(kind, id, words);
        }
    }

    pub(crate) fn set_has_arrived(&mut self, u: EeUnitsPmUnit, distance: f32) {
        self.finish_motion(u, distance, None);
    }

    pub(crate) fn finish_motion(&mut self, u: EeUnitsPmUnit, distance: f32, ripple: Option<Ge3DPoint>) {
        let flag = self.h.has_arrived(u.obj, distance);
        self.h.record_arrival(u.obj, flag, ripple);
    }

    pub(crate) fn set_angular(&mut self, u: EeUnitsPmUnit, yaw: f32, pitch: f32, roll: f32) {
        self.h.steer(u.obj, GeOrientation { yaw, pitch, roll }, None);
    }

    pub(crate) fn set_heading(&mut self, u: EeUnitsPmUnit, yaw_rate: f32, pitch_rate: f32, yaw: f32, pitch: f32) {
        self.h.steer(
            u.obj,
            GeOrientation { yaw: yaw_rate, pitch: pitch_rate, roll: 0. },
            Some(GeOrientation { yaw, pitch, roll: 0. }),
        );
    }
}

impl super::step::UnitStep<'_> {
    pub(super) fn steer(self, rate: GeOrientation, facing: Option<GeOrientation>) {
        let Some(u) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) else { return };
        u.complex.mAngularVelocity = rate;
        if let Some(facing) = facing {
            u.complex.mOrientation = facing;
        }
    }
}

// ---- the dispatch (each kind's vtable)

/// `EEPhysicsModel::Step`: the step of the unit's physics action, then the after-step work (not after action 2,
/// nor for a dead unit in another action).
pub fn step(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    let input = c.h.step_inputs(u.obj);
    step_action(c, k, u, input);
}

fn step_action(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, input: StepInputs) {
    match input.action {
        0 => step0(c, k, u),
        1 => step1(c, k, u),
        2 => {
            step2(c, k, u);
            return;
        }
        // Step3 re-bobs a stopped ship. Other stopped kinds have no
        // callback here, so the initial collision predicate is still valid.
        3 if input.stationary && k != Kind::Helicopter => {
            if matches!(k, Kind::Naval | Kind::Spaceship) {
                remove_bob(c, k, u);
                apply_bob(c, k, u);
            } else if !input.after_step_pending {
                return;
            }
        }
        3 | 4 => step4(c, k, u),
        5 => step5(c, k, u),
        _ => {
            if !input.alive || !input.after_step_pending {
                return;
            }
        }
    }
    after_step(c, k, u);
}

pub fn step0(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Land | Kind::Hovercraft => crate::units::pm_ground::land_step0(c, k, u),
        Kind::Naval => crate::units::pm_ground::naval_step0(c, k, u),
        Kind::SubmergedNaval => crate::units::pm_ground::sub_step0(c, k, u),
        Kind::SeaAnimal => crate::units::pm_ground::sea_animal_step0(c, k, u),
        Kind::Spaceship => crate::units::pm_ground::spaceship_step0(c, k, u),
        Kind::Airplane => crate::units::pm_air::airplane_step0(c, k, u),
        Kind::AirAnimal => crate::units::pm_air::air_animal_step0(c, k, u),
        Kind::Helicopter => crate::units::pm_air::heli_step0(c, k, u),
        Kind::Projectile => c.h.projectile_step0(u.obj),
        Kind::Missile => c.h.missile_step0(u.obj),
        Kind::Building => {}
    }
}

pub(crate) fn step1(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Land | Kind::Hovercraft => crate::units::pm_ground::land_step1(c, k, u),
        Kind::Naval => crate::units::pm_ground::naval_step1(c, k, u),
        Kind::SubmergedNaval | Kind::SeaAnimal => crate::units::pm_ground::sub_step1(c, k, u),
        Kind::Spaceship => crate::units::pm_ground::spaceship_step1(c, k, u),
        Kind::Airplane | Kind::AirAnimal => crate::units::pm_air::airplane_step1(c, k, u),
        Kind::Helicopter => crate::units::pm_air::heli_step1(c, k, u),
        Kind::Projectile | Kind::Missile | Kind::Building => {}
    }
}

pub(crate) fn step2(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Land | Kind::Hovercraft => {
            set_velocity(c, u, 0.0);
            c.set_angular(u, 0.0, 0.0, 0.0);
        }
        Kind::Naval => crate::units::pm_ground::naval_step2(c, k, u),
        Kind::SubmergedNaval | Kind::SeaAnimal => crate::units::pm_ground::sub_step2(c, k, u),
        Kind::Building => crate::units::pm_ground::building_step2(c, u),
        Kind::Airplane | Kind::AirAnimal => crate::units::pm_air::airplane_step2(c, k, u),
        Kind::Helicopter => crate::units::pm_air::heli_step2(c, k, u),
        Kind::Projectile => c.h.projectile_step2(u.obj),
        Kind::Missile | Kind::Spaceship => {}
    }
}

pub(crate) fn step4(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Land | Kind::Hovercraft => crate::units::pm_ground::land_step4(c, k, u),
        Kind::Naval => crate::units::pm_ground::naval_step4(c, k, u),
        Kind::SubmergedNaval | Kind::SeaAnimal => crate::units::pm_ground::sub_step4(c, k, u),
        Kind::Spaceship => crate::units::pm_ground::spaceship_step4(c, k, u),
        Kind::Airplane | Kind::AirAnimal => crate::units::pm_air::airplane_step4(c, k, u),
        Kind::Helicopter => crate::units::pm_air::heli_step4(c, k, u),
        Kind::Projectile | Kind::Missile | Kind::Building => {}
    }
}

pub(crate) fn step5(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Land | Kind::Hovercraft => crate::units::pm_ground::land_step5(c, k, u),
        Kind::Naval => crate::units::pm_ground::naval_step5(c, k, u),
        Kind::SubmergedNaval | Kind::SeaAnimal => crate::units::pm_ground::sub_step5(c, k, u),
        Kind::Spaceship => crate::units::pm_ground::spaceship_step5(c, k, u),
        Kind::Helicopter => crate::units::pm_air::heli_step5(c, k, u),
        Kind::Airplane | Kind::AirAnimal | Kind::Projectile | Kind::Missile | Kind::Building => {}
    }
}

pub(crate) fn apply_bob(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Naval => crate::units::pm_ground::naval_apply_bob(c, u),
        Kind::Helicopter => crate::units::pm_air::heli_apply_bob(c, u),
        _ => {}
    }
}

pub(crate) fn remove_bob(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Naval => crate::units::pm_ground::naval_remove_bob(c, u),
        Kind::Spaceship => crate::units::pm_ground::spaceship_remove_bob(c, u),
        Kind::Helicopter => crate::units::pm_air::heli_remove_bob(c, u),
        _ => {}
    }
}

pub(crate) fn move_unit(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Land | Kind::Hovercraft => move_by_push(c, u, true),
        Kind::Naval | Kind::Spaceship => move_by_push(c, u, false),
        Kind::SubmergedNaval | Kind::SeaAnimal => crate::units::pm_ground::sub_move(c, u),
        Kind::Helicopter => crate::units::pm_air::heli_move(c, u),
        Kind::Airplane | Kind::AirAnimal | Kind::Projectile | Kind::Missile | Kind::Building => {}
    }
}

pub(crate) fn collide(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Land | Kind::Hovercraft | Kind::Naval | Kind::Building | Kind::Spaceship => collide_base(c, k, u),
        Kind::SubmergedNaval | Kind::SeaAnimal => crate::units::pm_ground::sub_collide(c, k, u),
        Kind::Helicopter => crate::units::pm_air::heli_collide(c, k, u),
        Kind::Airplane | Kind::AirAnimal | Kind::Projectile | Kind::Missile => {}
    }
}

pub(crate) fn after_step(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    match k {
        Kind::Airplane | Kind::AirAnimal | Kind::Projectile | Kind::Missile | Kind::Building => {}
        _ => after_step_base(c, k, u),
    }
}

pub(crate) fn push_moving(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, o: EeUnitsPmUnit) -> bool {
    let other = c.h.collision_motion(o.obj);
    push_moving_with(c, k, u, o, other)
}

fn push_moving_with(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, o: EeUnitsPmUnit, other: CollisionMotion) -> bool {
    let own = c.h.collision_motion(u.obj);
    match k {
        Kind::Naval | Kind::Spaceship => crate::units::pm_ground::push_moving_naval(c, u, o, own, other),
        _ => push_moving_base(c, u, o, own, other),
    }
}

/// `ClipStep(unit, move, io, out)`: whether the step stands (`io` moved back or slid when it does not).
pub(crate) fn clip_step(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, mv: GeVector, io: &mut Ge3DPoint) -> bool {
    match k {
        Kind::Land | Kind::Hovercraft => crate::units::pm_ground::land_clip_step(c, u, mv, io),
        Kind::Naval => crate::units::pm_ground::naval_clip_step(c, u, mv, io),
        Kind::SubmergedNaval | Kind::SeaAnimal => crate::units::pm_ground::sub_clip_step(c, u, mv, io),
        Kind::Spaceship => crate::units::pm_ground::spaceship_clip_step(c, u, mv, io),
        Kind::Helicopter => crate::units::pm_air::air_clip_step(c, u, mv, io),
        Kind::Airplane | Kind::AirAnimal => crate::units::pm_air::airplane_clip_step(c, u, mv, io),
        Kind::Projectile | Kind::Missile | Kind::Building => clip_step_base(c, mv, io),
    }
}

/// `TurnToward(unit, from, to, outA, outB, outC, facing)`: (the angle left, the new rate, the new heading).
pub(crate) fn turn_toward(
    c: &mut Ctx,
    k: Kind,
    u: EeUnitsPmUnit,
    from: Ge3DPoint,
    to: Ge3DPoint,
    facing: bool,
) -> (f32, f32, f32) {
    match k {
        Kind::Airplane | Kind::Spaceship => {
            if rd!(c, u, mCurrentPhysicsOrder) == 5 {
                turn_toward_base(c, u, from, to, facing)
            } else {
                steady_turn(c, u)
            }
        }
        Kind::AirAnimal | Kind::SeaAnimal => crate::units::pm_ground::circling_turn(c, u, from, to, facing),
        _ => turn_toward_base(c, u, from, to, facing),
    }
}

pub(crate) fn approach_pitch(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, current: f32, target: f32) -> (f32, f32) {
    let rate = c.h.angular_velocity(u.obj).pitch;
    let mode = pitch_mode(c, k, u, rate, target - current);
    // EEPMNaval's own: the class's rates; every other kind's the base's over its PitchMode
    approach_pitch_with(c, u, k == Kind::Naval, mode, current, target)
}

pub(crate) fn pitch_mode(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, rate: f32, angle: f32) -> MotionMode {
    pitch_mode_with(c, u, matches!(k, Kind::Naval | Kind::Spaceship), rate, angle)
}

pub(crate) fn accelerate(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, distance: f32, turn: f32) -> f32 {
    if k == Kind::SeaAnimal {
        return crate::units::pm_ground::sea_animal_accelerate(c, k, u, distance, turn);
    }
    let (speed, max_speed, accel, mode) = if matches!(k, Kind::Airplane | Kind::AirAnimal) {
        let sample = c.h.motion(u.obj);
        (sample.speed, sample.linear.max, sample.linear.accel, speed_mode(c, k, u, distance, turn))
    } else {
        let helicopter = k == Kind::Helicopter;
        let input = c.h.speed_input(u.obj, helicopter);
        let mode = speed_mode_for(c, u, helicopter, distance, turn, input);
        (input.speed, input.max_speed, input.accel, mode)
    };
    accelerate_with(c, u, speed, max_speed, accel, distance, mode)
}

pub(crate) fn speed_mode(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, distance: f32, turn: f32) -> MotionMode {
    match k {
        Kind::Helicopter => speed_mode_with(c, u, true, distance, turn),
        Kind::Airplane | Kind::AirAnimal => crate::units::pm_air::airplane_speed_mode(c, k, u, distance, turn),
        Kind::SeaAnimal => crate::units::pm_ground::sea_animal_speed_mode(c, u, distance, turn),
        _ => speed_mode_with(c, u, false, distance, turn),
    }
}

/// `ComputePitch` (the airplanes', the helicopter's, the sea animal's; the others have none: the value).
pub(crate) fn compute_pitch(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, v: f32) -> f32 {
    match k {
        Kind::Airplane | Kind::AirAnimal => crate::units::pm_air::displayed_dive(c, u, v, 0.261_799_4),
        Kind::SeaAnimal => crate::units::pm_air::displayed_dive(c, u, v, 0.436_332_32),
        Kind::Helicopter => crate::units::pm_air::heli_compute_pitch(c, u, v),
        _ => v,
    }
}

/// `ComputeRoll` (the airplanes', the helicopter's, the sea animal's; the others have none: 0).
pub fn compute_roll(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit, v: f32) -> f32 {
    model_roll(c.h, k, u, v)
}

fn model_roll(h: &mut dyn PmHost, k: Kind, u: EeUnitsPmUnit, v: f32) -> f32 {
    match k {
        Kind::Airplane | Kind::AirAnimal | Kind::SeaAnimal => crate::units::pm_air::bank_for_turn(h, u, v),
        Kind::Helicopter => crate::units::pm_air::heli_compute_roll(h, u, v),
        _ => 0.0,
    }
}

// ---- the base model's arithmetic leaves (with their USST notes)

/// `TurnTowardAngle`: (the angle left, the new rate, the new heading).
pub(crate) fn turn_toward_angle(
    c: &mut Ctx,
    u: EeUnitsPmUnit,
    current: f32,
    target: f32,
    flag: bool,
) -> (f32, f32, f32) {
    let mut i = c.h.turn_input(u.obj, flag);
    i.tick_seconds = c.t.tick_seconds;
    i.ticks_per_second = c.t.ticks_per_second;
    i.current = current;
    i.target = target;
    let t = physics::turn_toward_angle(&i);
    if c.h.noting() {
        let words = [
            bits(i.tick_seconds),
            bits(i.ticks_per_second),
            bits(i.accel),
            bits(i.max),
            bits(i.inverse_accel),
            bits(i.rate),
            bits(current),
            bits(target),
            u32::from(i.use_facing),
            u32::from(i.broadside),
            if flag { bits(i.facing_offset) } else { 0 },
            bits(t.delta),
            bits(t.rate),
            bits(t.heading),
        ];
        c.note(NOTE_TURN, u, &words);
    }
    (t.delta, t.rate, t.heading)
}

/// `EEPhysicsModel::TurnToward`: toward the bearing from `from` to `to`.
pub(crate) fn turn_toward_base(
    c: &mut Ctx,
    u: EeUnitsPmUnit,
    from: Ge3DPoint,
    to: Ge3DPoint,
    facing: bool,
) -> (f32, f32, f32) {
    let bearing = um_arctan2(-(to.x - from.x), to.y - from.y);
    let location = c.h.location(u.obj);
    let current = heading(&location);
    turn_toward_angle(c, u, current, bearing, facing)
}

/// `SteadyTurn`: (0, the new rate, the new heading).
pub(crate) fn steady_turn(c: &mut Ctx, u: EeUnitsPmUnit) -> (f32, f32, f32) {
    let step = c.t.tick_seconds;
    let SteadyTurnInputs { accel, max, rate, order, command, location } = c.h.steady_turn_inputs(u.obj);
    let current = heading(&location);
    let t = physics::steady_turn(rate, current, step, accel, max, order as i32, command);
    if c.h.noting() {
        let words = [
            bits(step),
            bits(accel),
            bits(max),
            bits(rate),
            bits(current),
            order,
            command,
            bits(t.rate),
            bits(t.heading),
        ];
        c.note(NOTE_STEADY_TURN, u, &words);
    }
    (0.0, t.rate, t.heading)
}

/// `SpinDown`: (the new rate, the new heading).
pub(crate) fn spin_down(c: &mut Ctx, u: EeUnitsPmUnit) -> (f32, f32) {
    let location = c.h.location(u.obj);
    spin_down_at(c, u, &location)
}

pub(crate) fn spin_down_at(c: &mut Ctx, u: EeUnitsPmUnit, location: &GeTransformation) -> (f32, f32) {
    let step = c.t.tick_seconds;
    let current = heading(location);
    let EeUnitsTurnIn { rate, accel, max, .. } = c.h.turn_input(u.obj, false);
    let t = physics::spin_down(rate, current, step, accel, max);
    if c.h.noting() {
        let words = [bits(step), bits(accel), bits(max), bits(rate), bits(current), bits(t.rate), bits(t.heading)];
        c.note(NOTE_SPIN_DOWN, u, &words);
    }
    (t.rate, t.heading)
}

fn pitch_in(c: &mut Ctx, u: EeUnitsPmUnit, naval: bool) -> EeUnitsPitchIn {
    let Rates { accel, max, inverse_accel } = if naval {
        let class = c.h.class(u.obj);
        Rates { accel: class.angular_acceleration, max: class.max_angular_velocity, inverse_accel: 0. }
    } else {
        c.h.motion(u.obj).angular
    };
    EeUnitsPitchIn {
        tick_seconds: c.t.tick_seconds,
        ticks_per_second: c.t.ticks_per_second,
        accel,
        max,
        inverse_accel,
        rate: c.h.angular_velocity(u.obj).pitch,
        naval: u8::from(naval),
    }
}

/// `EEPMPitchMode` (the base's or, `naval`, `EEPMNaval`'s).
fn pitch_mode_with(c: &mut Ctx, u: EeUnitsPmUnit, naval: bool, rate: f32, angle: f32) -> MotionMode {
    let i = pitch_in(c, u, naval);
    let mode = physics::pitch_mode(&i, rate, angle);
    if c.h.noting() {
        let words = [
            u32::from(i.naval),
            bits(i.tick_seconds),
            bits(i.ticks_per_second),
            bits(i.accel),
            bits(i.inverse_accel),
            bits(rate),
            bits(angle),
            mode as u32,
        ];
        c.note(NOTE_PITCH_MODE, u, &words);
    }
    mode
}

/// `EEPMApproachPitch`: (the new rate, the new pitch).
fn approach_pitch_with(
    c: &mut Ctx,
    u: EeUnitsPmUnit,
    naval: bool,
    mode: MotionMode,
    current: f32,
    target: f32,
) -> (f32, f32) {
    let i = pitch_in(c, u, naval);
    let t = physics::approach_pitch(&i, current, target, mode);
    if c.h.noting() {
        let words = [
            u32::from(i.naval),
            bits(i.tick_seconds),
            bits(i.accel),
            bits(i.max),
            bits(i.rate),
            bits(current),
            bits(target),
            mode as u32,
            bits(t.rate),
            bits(t.heading),
        ];
        c.note(NOTE_APPROACH_PITCH, u, &words);
    }
    (t.rate, t.heading)
}

/// `PitchTowardSlope`: (the pitch rate, the pitch) toward the slope from `from` to `to`.
pub(crate) fn pitch_toward_slope(
    c: &mut Ctx,
    k: Kind,
    u: EeUnitsPmUnit,
    from: Ge3DPoint,
    to: Ge3DPoint,
    distance: f32,
) -> (f32, f32) {
    let location = c.h.location(u.obj);
    let angle = um_arccos(-forward(&location).z) - HALF_PI;
    if distance > 0.0 {
        let target = um_arccos(-((to.z - from.z) / distance)) - HALF_PI;
        approach_pitch(c, k, u, angle, target)
    } else {
        (0.0, angle)
    }
}

/// `EEPMAccelerate`: the speed after the mode.
pub(crate) fn accelerate_with(
    c: &mut Ctx,
    u: EeUnitsPmUnit,
    speed: f32,
    max_speed: f32,
    accel: f32,
    distance: f32,
    mode: MotionMode,
) -> f32 {
    let i = EeUnitsSpeedIn {
        tick_seconds: c.t.tick_seconds,
        speed,
        max_speed,
        accel,
        waypoints: c.h.waypoint_count(u.obj),
        ..Default::default()
    };
    let result = physics::accelerate(&i, distance, mode);
    if c.h.noting() {
        let words = [
            bits(i.tick_seconds),
            bits(speed),
            bits(max_speed),
            bits(accel),
            i.waypoints as u32,
            bits(distance),
            mode as u32,
            bits(result),
        ];
        c.note(NOTE_ACCELERATE, u, &words);
    }
    result
}

/// `EEPMSpeedMode` (`helicopter`: `EEPMHelicopter::SpeedMode`).
pub(crate) fn speed_mode_with(c: &mut Ctx, u: EeUnitsPmUnit, helicopter: bool, distance: f32, turn: f32) -> MotionMode {
    let input = c.h.speed_input(u.obj, helicopter);
    speed_mode_for(c, u, helicopter, distance, turn, input)
}

fn speed_mode_for(
    c: &mut Ctx,
    u: EeUnitsPmUnit,
    helicopter: bool,
    distance: f32,
    turn: f32,
    mut i: EeUnitsSpeedIn,
) -> MotionMode {
    i.tick_seconds = c.t.tick_seconds;
    i.ticks_per_second = c.t.ticks_per_second;
    if !helicopter && i.slope_penalty < 1.0 {
        let location = c.h.location(u.obj);
        i.terrain_pitch = c.h.terrain_pitch(&location);
    }
    let mode = physics::speed_mode(&i, distance, turn, helicopter);
    if c.h.noting() {
        let words = [
            u32::from(helicopter),
            bits(i.tick_seconds),
            bits(i.ticks_per_second),
            bits(i.speed),
            bits(i.max_speed),
            bits(i.accel),
            bits(i.inverse_accel),
            bits(i.yaw_rate),
            bits(i.slope_penalty),
            i.waypoints as u32,
            bits(if i.waypoints >= 2 { i.path_length } else { distance }),
            bits(i.terrain_pitch),
            bits(distance),
            bits(turn),
            mode as u32,
        ];
        c.note(NOTE_SPEED_MODE, u, &words);
    }
    mode
}

impl crate::units::step::UnitStep<'_> {
    pub(super) fn push_motion(
        self,
        speed: f32,
        tick: &EeUnitsPmTick,
    ) -> (crate::units::motion::EeUnitsPushIn, crate::units::motion::EeUnitsPush) {
        let mut input = crate::units::motion::EeUnitsPushIn {
            period: tick.collision_period,
            max_velocity: speed,
            tick_seconds: tick.tick_seconds,
            ..Default::default()
        };
        if let Some(u) = self.key.and_then(|k| self.world.units().get(k)) {
            input.loc_x = u.physical_model.location.x();
            input.loc_y = u.physical_model.location.y();
            input.push_x = u.complex.mPushVelocityX;
            input.push_y = u.complex.mPushVelocityY;
        }
        let result = self.world.with_unit_store_ctx(|s, d| {
            crate::units::motion::step_push(s, &mut d.unit_notes().reads, self.id, self.handle, &input)
        });
        (input, result)
    }

    pub(super) fn level_roll(self, before: f32, elapsed: f32) -> f32 {
        let roll = self.world.with_unit_store_ctx(|s, d| {
            crate::units::motion::step_roll(s, &mut d.unit_notes().reads, self.id, self.handle, before, elapsed)
        });
        if let Some(u) = self.key.and_then(|k| self.world.units_mut().get_mut(k)) {
            u.complex.mRoll = roll;
            return roll;
        }
        0.
    }
}

/// `EEPMPush`: the collision push's arithmetic (motion.rs over the store) with its USST note.
pub(crate) fn push_step(c: &mut Ctx, u: EeUnitsPmUnit, speed: f32) -> crate::units::motion::EeUnitsPush {
    let (input, p) = c.h.push_motion(u.obj, speed, &c.t);
    if c.h.noting() {
        let mut words = [
            bits(input.push_x),
            bits(input.push_y),
            input.period,
            bits(speed),
            bits(input.tick_seconds),
            bits(input.loc_x),
            bits(input.loc_y),
            0,
            0,
            0,
            0,
            0,
            0,
        ];
        if p.moving != 0 {
            words[7] = 1;
            words[8] = u32::from(p.dy + p.dx > MOVE_DISTANCE);
            words[9] = bits(p.dx);
            words[10] = bits(p.dy);
            words[11] = bits(p.x);
            words[12] = bits(p.y);
        }
        c.note(NOTE_PUSH, u, &words);
    }
    p
}

// ---- the base model's bodies

/// `EEPhysicsModel::Move` (`on_ground`; `MoveByPush(unit, false)` is EEPMNaval's and EEPMSpaceship's copy): the
/// collision push applied onto a tile the unit can stand on, the idle shuffle started or stopped, the push cleared.
pub(crate) fn move_by_push(c: &mut Ctx, u: EeUnitsPmUnit, on_ground: bool) {
    let mut stopped = false;
    let max = c.h.motion(u.obj).linear.max;
    let p = push_step(c, u, max);
    if p.moving != 0 {
        let ty = floor(p.y);
        let tx = floor(p.x);
        let mut free = c.h.can_stand_on(u.obj, tx, ty);
        let (_, ux, uy) = c.h.rts_summary(u.obj);
        if free
            && (ux as i64 - tx as i64).abs() == 1
            && (uy as i64 - ty as i64).abs() == 1
            && !c.h.can_stand_on(u.obj, tx, uy)
            && !c.h.can_stand_on(u.obj, ux, ty)
        {
            free = false;
        }
        if free {
            let (mut time, delay) = read_cx(c, u, |cx| (cx.mCollisionResolutionCount, cx.mF24C));
            let (_, tile_x, tile_y) = c.h.rts_summary(u.obj);
            if (tx != tile_x || ty != tile_y) && time == 0.0 && delay != 0.0 {
                time = c.t.tick_time + delay;
            }
            c.h.set_location_xy(u.obj, p.x, p.y);
            wr!(c, u, mCollisionResolutionCount, time);
            let (mut action, radius) = read_cx(c, u, |cx| (cx.mCurrentPhysicsAction, cx.mCollisionRadius));
            if action == 5 && radius >= MINIMUM_SPEED {
                c.set_angular(u, 0.0, 0.0, 0.0);
                action = rd!(c, u, mCurrentPhysicsAction);
            }
            if action != 5 && action != 0 {
                if p.past_move != 0 {
                    let animation = rd!(c, u, mAnimation);
                    if c.h.command_type(u.obj) == ACTION_IDLE && (animation == 0 || animation == 7 || animation == 8) {
                        c.h.set_animation(u.obj, 0xd, -1, true);
                        if rb!(c, u, mIsAnimationPaused) {
                            wr!(c, u, mIsAnimationPaused, false);
                        }
                        let frame = c.h.frame_time(u.obj, 13);
                        if rd!(c, u, mAnimationTime) as u32 != frame {
                            wr!(c, u, mAnimationTime, frame as u32);
                        }
                    } else if rd!(c, u, mAnimation) == 0xd && rb!(c, u, mIsAnimationPaused) {
                        wr!(c, u, mIsAnimationPaused, false);
                    }
                } else {
                    stopped = true;
                }
            }
            wr!(c, u, mCollisionResolutionCount, c.t.tick_time + rd!(c, u, mCollisionResolutionCount));
            if on_ground && !c.h.is_swimming(u.obj) {
                let location = c.h.location(u.obj);
                c.h.place_on_ground(u.obj, position(&location));
            }
            c.h.refresh_transformation(u.obj);
        } else {
            stopped = true;
        }
    } else {
        stopped = true;
    }
    if stopped && c.h.idle_shuffle(u.obj) {
        c.h.set_animation(u.obj, 7, -1, true);
    }
    clear_push(c, u);
}

/// `EEPhysicsModel::AfterStep`: the roll levelled (motion.rs over the store), then the collisions resolved
/// (`Collide`, `Move`) unless the unit rests with no push; a resting or non-collidable unit's collision time cleared.
pub(crate) fn after_step_base(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    let (before, mut collidable, mut needs_resolution) = c.h.after_step_inputs(u.obj);
    if before != 0.0 {
        let step = c.t.tick_seconds;
        let after = c.h.level_roll(u.obj, before, step);
        if c.h.noting() {
            c.note(NOTE_ROLL, u, &[bits(before), bits(step), bits(after)]);
        }
        // A roll write or diagnostic callback may have changed contacts.
        (_, collidable, needs_resolution) = c.h.after_step_inputs(u.obj);
    }
    if !needs_resolution {
        return;
    }
    if collidable {
        if c.h.collision_at_rest(u.obj) {
            wr!(c, u, mCollisionResolutionCount, 0.0);
            if c.h.idle_shuffle(u.obj) {
                c.h.set_animation(u.obj, 7, -1, true);
            }
        } else {
            collide(c, k, u);
            move_unit(c, k, u);
        }
    } else {
        wr!(c, u, mCollisionResolutionCount, 0.0);
    }
}

/// `EEPhysicsModel::Collide`: the unit pushed against each unit it touches (`PushMoving` for two large mobile units,
/// else `Push`) until one is handled; closed gates and citizens working elsewhere skipped.
pub(crate) fn collide_base(c: &mut Ctx, k: Kind, u: EeUnitsPmUnit) {
    let speed = rd!(c, u, mCollisionRadius);
    for other in c.h.contact_snapshot(u.obj) {
        let o = c.h.view(other);
        // each contact is judged on its own
        let mut collides = true;
        if rb!(c, o, mIsCitizen) {
            let kind = c.h.goal_kind(other);
            if kind == GOAL_GATHER || kind == GOAL_BUILD_REPAIR {
                if !rb!(c, u, mIsCitizen) {
                    collides = false;
                } else {
                    let own = c.h.goal_kind(u.obj);
                    if own != kind {
                        collides = false;
                    } else if own == GOAL_GATHER {
                        collides = c.h.gather_resource(u.obj) == c.h.gather_resource(other);
                    } else {
                        collides = c.h.build_target(u.obj) == c.h.build_target(other);
                    }
                }
            }
        }
        match c.h.contact_gate(other) {
            2 => continue,
            1 => collides = true,
            _ => {}
        }
        if collides {
            let motion = c.h.collision_motion(other);
            if speed >= MINIMUM_SPEED && motion.radius >= MINIMUM_SPEED && motion.max_velocity > 0. {
                if push_moving_with(c, k, u, o, motion) {
                    return;
                }
            } else if push_with(c, u, o, motion) {
                return;
            }
        }
    }
}

/// The C++'s `GE3DLine::IntersectsIn2D(other, t, otherT)`: the parameters written only on a crossing.
pub(crate) fn intersect_2d(a: &Ge3DLine, b: &Ge3DLine, t: &mut f32, ot: &mut f32) -> bool {
    match a.intersects_in_2d(b) {
        Some((x, y)) => {
            *t = x;
            *ot = y;
            true
        }
        None => false,
    }
}

/// `EEPhysicsModel::PushMoving`: a moving unit running into another: the smaller one pushed aside, or this one
/// stopped, slowed or backed off (a stuck one sent idle); true when it gave up its goals.
fn push_moving_base(
    c: &mut Ctx,
    u: EeUnitsPmUnit,
    o: EeUnitsPmUnit,
    own: CollisionMotion,
    other: CollisionMotion,
) -> bool {
    let mut result = false;
    let speed = own.radius;
    let other_speed = other.radius;
    let mut slow = 0.75f32;
    let mut t = 0.0f32;
    let mut ot = 0.0f32;
    let mut sign = 1.0f32;
    let mut other_sign = 1.0f32;
    let mut other_left = 0.0f32;
    let mut left = 0.0f32;
    let location = own.location;
    let mut direction = forward(&location);
    let other_location = other.location;
    let mut other_direction = forward(&other_location);
    direction.normalize();
    other_direction.normalize();
    let mut angle = um_abs(um_arccos(direction.dot(other_direction)));
    while angle > PI {
        angle -= PI;
    }
    if angle > HALF_PI {
        angle = PI - angle;
    }
    direction.x = direction.x * speed;
    direction.y = direction.y * speed;
    direction.z = direction.z * speed;
    other_direction.x = other_direction.x * other_speed;
    other_direction.y = other_direction.y * other_speed;
    other_direction.z = other_direction.z * other_speed;
    let line = Ge3DLine { start: position(&location), direction };
    let other_line = Ge3DLine { start: position(&other_location), direction: other_direction };
    let crossing = intersect_2d(&line, &other_line, &mut t, &mut ot);
    let x = -other_direction.x;
    other_direction.x = other_direction.y;
    other_direction.y = x;
    let cross_line = Ge3DLine { start: other_line.start, direction: other_direction };
    let (mut cross_t, mut cross_ot) = (0.0f32, 0.0f32);
    let near = if intersect_2d(&line, &cross_line, &mut cross_t, &mut cross_ot)
        && um_abs(cross_ot) * other_speed <= 0.5
        && ((cross_t > 0.0 && cross_t <= (other_speed + speed) * 0.5) || own.velocity == 0.0)
        && angle <= FIVE_DEGREES
    {
        t = if cross_t > 0.0 { 0.5 } else { -0.5 };
        true
    } else {
        false
    };
    if crossing {
        if t > 0.0 && t < CONTACT_WINDOW {
            t = -t;
        }
        if ot > 0.0 && ot < CONTACT_WINDOW {
            ot = -ot;
        }
        sign = if t > 0.0 { -1.0 } else { 1.0 };
        other_sign = if ot > 0.0 { -1.0 } else { 1.0 };
        if t < 0.0 {
            t = -t;
        }
        if ot < 0.0 {
            ot = -ot;
        }
    }
    if near || (crossing && t < 0.75 && ot < 0.75) {
        if other_speed <= speed && !near && other.max_velocity > 0.0 {
            if own.velocity > 0.0 && other.velocity > 0.0 && other_speed == speed {
                if c.h.waypoint_count(o.obj) > 0 {
                    c.h.path_length(o.obj, &mut other_left);
                }
                if c.h.waypoint_count(u.obj) > 0 {
                    c.h.path_length(u.obj, &mut left);
                }
                if left > other_left || (other_left == left && unit_id(c, o) < unit_id(c, u)) {
                    let v = own.velocity * 0.25;
                    set_velocity(c, u, v);
                    wr!(c, u, mCollisionResolutionCount, 0.0);
                }
            }
            let dx = other_line.direction.x;
            let dx = other.max_velocity * (1.25 - t) * dx * other_sign;
            let dir_y = other_line.direction.y;
            let dy = other.max_velocity * (1.25 - t) * dir_y * other_sign;
            add_push(c, o, dx, dy);
        } else {
            if own.velocity > 0.0 && near {
                if own.state == 2 {
                    give_up(c, u);
                    result = true;
                } else if own.state == 0 && other.velocity == 0.0 {
                    c.h.set_blocking_unit(u.obj, o.obj);
                } else {
                    let v = own.velocity;
                    slow = (if v < t { t } else { v }) - 0.5;
                }
            }
            let speed_next = slow + 0.5;
            let max = c.h.motion(u.obj).linear.max;
            let dx = line.direction.x;
            let dx = max * (speed_next - t) * dx * sign;
            let dir_y = line.direction.y;
            let dy = max * (speed_next - t) * dir_y * sign;
            add_push(c, u, dx, dy);
            if slow > 0.0 {
                let v = rd!(c, u, mVelocity) * 0.5;
                set_velocity(c, u, v);
            } else {
                set_velocity(c, u, 0.0);
                wr!(c, u, mCollisionResolutionCount, rd!(c, u, mCollisionResolutionCount) + c.t.tick_time);
            }
            nudge_stationary(c, o);
        }
    }
    result
}

/// A stuck unit gives up (`PushMoving`'s collision state 2): no blocker, stopped, physics action 6, its goals
/// cleared, then idle (or, a wood gatherer, looking for new wood) and `ActionChanged`.
pub(crate) fn give_up(c: &mut Ctx, u: EeUnitsPmUnit) {
    c.h.set_blocking_unit(u.obj, 0);
    wr!(c, u, mCollisionResolutionCount, 0.0);
    set_velocity(c, u, 0.0);
    if rd!(c, u, mCurrentPhysicsAction) != 6 {
        wr!(c, u, mCurrentPhysicsAction, 6);
    }
    c.h.clear_goal_queue(u.obj);
    if rd!(c, u, mCollisionState) != 0 {
        wr!(c, u, mCollisionState, 0);
    }
    let mut wood = false;
    if c.h.goal_kind(u.obj) == GOAL_GATHER {
        let resource = c.h.gather_resource(u.obj);
        wood = resource != 0 && c.h.resource_type(resource) == RESOURCE_WOOD;
    }
    c.h.start_action(u.obj, if wood { ACTION_FIND_NEW_RESOURCE } else { ACTION_IDLE as i32 });
    c.h.action_changed(u.obj);
}

/// `EEPhysicsModel::Push`: the other unit pushed off an overlapping one; the unit stopped at its last waypoint under
/// the other; a large enemy tramples a small one (world flag 2). Always false.
pub(crate) fn push(c: &mut Ctx, u: EeUnitsPmUnit, o: EeUnitsPmUnit) -> bool {
    let other = c.h.collision_motion(o.obj);
    push_with(c, u, o, other)
}

fn push_with(c: &mut Ctx, u: EeUnitsPmUnit, o: EeUnitsPmUnit, other: CollisionMotion) -> bool {
    let PushInputs { motion: own, final_waypoint, friendly } = c.h.push_inputs(u.obj, o.obj);
    let radius = own.radius;
    let other_radius = other.radius;
    let location = own.location;
    let other_location = other.location;
    let dx = location.x() - other_location.x();
    let dy = location.y() - other_location.y();
    let reach = (other_radius + radius) * 0.5;
    let reach_squared = reach * reach;
    let mut x_squared = dx * dx;
    let mut y_squared = dy * dy;
    if y_squared + x_squared > reach_squared {
        return false;
    }
    if x_squared == 0.0 && y_squared == 0.0 {
        x_squared = 0.1;
        y_squared = 0.1;
    }
    let distance_squared = y_squared + x_squared;
    let share = x_squared / distance_squared;
    let push = (reach_squared - distance_squared) * (radius / other_radius);
    let move_x = if dx < 0.0 { push * share } else { -(push * share) };
    let move_y = if dy < 0.0 { (1.0 - share) * push } else { -((1.0 - share) * push) };
    if let Some(next) = final_waypoint {
        let other_2d = Ge2DPoint { x: other_location.x(), y: other_location.y() };
        let next_2d = Ge2DPoint { x: next.x, y: next.y };
        let half = other_radius * 0.5;
        if next_2d.distance_to_squared(other_2d) < half * half {
            set_velocity(c, u, 0.0);
            if rd!(c, u, mCollisionState) != 8 {
                wr!(c, u, mCollisionState, 8);
            }
        }
    }
    if !(other_radius > radius) && other.max_velocity > 0.0 {
        if other_radius == radius
            && own.melee
            && friendly
            && rd!(c, u, mVelocity) > 0.0
            && rd!(c, o, mReloadTimer) != 0
            && c.h.goal_kind(o.obj) == GOAL_ATTACK_UNIT
            && c.h.goal_kind(u.obj) == GOAL_ATTACK_UNIT
        {
            let goal = c.h.goal_location(u.obj);
            let location = c.h.location(u.obj);
            let here = position(&location);
            if here.distance_to_squared(goal) < radius + radius + 4.0 {
                let other_location = c.h.location(o.obj);
                let there = position(&other_location);
                let mut to_other = GeVector { x: there.x - here.x, y: there.y - here.y, z: there.z - here.z };
                to_other.normalize();
                let mut ahead = forward(&location);
                ahead.normalize();
                let speed = rd!(c, u, mVelocity);
                ahead.x = speed * ahead.x;
                ahead.y = speed * ahead.y;
                ahead.z = speed * ahead.z;
                let dot = to_other.x * ahead.x + to_other.z * ahead.z + to_other.y * ahead.y;
                if dot > 0.0 {
                    let turn = rotation(um_arctan2(location.m[1][0], location.m[0][0]), 0.0, 0.0);
                    let velocity = turn.apply_vector(GeVector { x: 0.0, y: speed, z: 0.0 });
                    let scale = dot / (to_other.x * to_other.x + to_other.z * to_other.z + to_other.y * to_other.y);
                    write_cx(c, u, |cx| {
                        cx.mPushVelocityX -= velocity.x;
                        cx.mPushVelocityY -= velocity.y;
                        cx.mPushVelocityX -= to_other.x * scale;
                        cx.mPushVelocityY -= to_other.y * scale;
                    });
                }
            }
        }
        let mut other_move_x = move_x;
        let mut other_move_y = move_y;
        if c.h.goal_kind(u.obj) == GOAL_ATTACK_UNIT && o.obj == c.h.attack_target(u.obj) {
            other_move_x = move_x * 0.25;
            other_move_y = move_y * 0.25;
        }
        add_push(c, o, other_move_x, other_move_y);
    } else {
        nudge_stationary(c, o);
    }
    let sample = c.h.motion(o.obj);
    if sample.speed == 0.0 && (other_radius > radius || sample.linear.max == 0.0) {
        write_cx(c, u, |cx| {
            cx.mPushVelocityX -= move_x + move_x;
            cx.mPushVelocityY -= move_y + move_y;
        });
    }
    if (c.t.detection_flags & 2) == 0
        || !(rd!(c, u, mVelocity) > 0.0)
        || rd!(c, o, mVelocity) != 0.0
        || c.h.class(o.obj).tile_size != 1
        || !(other_radius < radius)
        || !(distance_squared > c.t.trample_min)
        || friendly
    {
        return false;
    }
    c.h.trample(u.obj, o.obj);
    false
}

/// One of `ClipStep`'s edge planes: a location on or below it is cut back along the move (to the plane, at most the
/// whole move) and nudged inside, then, still on or below it, slid along the plane's normal and nudged again.
fn clip_edge(plane: &Ge3DPlane, move_line: &mut Ge3DLine, io: &mut Ge3DPoint, sx: f32, sy: f32, restart: bool) -> bool {
    if !plane.is_point_on_or_below(*io) {
        return false;
    }
    let mut t = match move_line.intersects_plane(plane) {
        Some(v) if !(v > 0.0 || v < -1.0) => v,
        _ => -1.0,
    };
    *io = move_line.point_at(t);
    io.x = io.x + sx * EDGE_OFFSET;
    io.y = io.y + sy * EDGE_OFFSET;
    if plane.is_point_on_or_below(*io) {
        let edge_line = Ge3DLine { start: *io, direction: plane.normal };
        // a parallel normal leaves the parameter as it was (the C++'s ignored result)
        if let Some(v) = edge_line.intersects_plane(plane) {
            t = v;
        }
        *io = edge_line.point_at(t);
        io.x = io.x + sx * EDGE_OFFSET;
        io.y = io.y + sy * EDGE_OFFSET;
    }
    if restart {
        move_line.start = *io;
    }
    true
}

/// `EEPhysicsModel::ClipStep`: the new location kept on the map (a move off the map undone; one through the
/// terrain's edge planes cut back and slid inside); false when the move was changed.
pub(crate) fn clip_step_base(c: &mut Ctx, mv: GeVector, io: &mut Ge3DPoint) -> bool {
    let x = floor(io.x);
    let y = floor(io.y);
    let mut result = true;
    if mv.x != 0.0 || mv.y != 0.0 || mv.z != 0.0 {
        let mut move_line = Ge3DLine { start: *io, direction: mv };
        if c.h.tile(x, y) != 0 {
            let planes = c.h.edge_planes();
            if c.h.tile(x - 1, y - 1) == 0 {
                if clip_edge(&planes[0], &mut move_line, io, 1.0, 1.0, true) {
                    result = false;
                }
            } else if c.h.tile(x + 1, y + 1) == 0 && clip_edge(&planes[1], &mut move_line, io, -1.0, -1.0, true) {
                result = false;
            }
            if c.h.tile(x - 1, y + 1) == 0 {
                if clip_edge(&planes[2], &mut move_line, io, 1.0, -1.0, false) {
                    result = false;
                }
            } else if c.h.tile(x + 1, y - 1) == 0 && clip_edge(&planes[3], &mut move_line, io, -1.0, 1.0, false) {
                result = false;
            }
        } else {
            *io = move_line.point_at(-1.0);
            result = false;
        }
    }
    result
}

// ---- the C++ entry points

impl EeUnitsPmTick {
    /// Read the game clock alongside the unit and collision period. The layout
    /// and clock are shared records, independent of the unit arena.
    pub(super) fn from_world(world: &crate::World) -> Self {
        let mut out = EeUnitsPmTick::default();
        if let Some(view) = crate::world::WorldView::from_world(world) {
            if let Some(p) = view.physics() {
                out.tick_seconds = p.mTickSeconds;
                out.ticks_per_second = p.mTicksPerGameSecond;
                out.tick_time = p.mTickTime;
                out.game_time = p.mGameTime;
            }
            out.detection_flags = view.fields().get().mCollisionDetectionFlags as u32;
        }
        out.collision_period = world.collision_period;
        out.height_epsilon = 0.01; // kHeightEpsilon
        out
    }
}

/// Launches store the initial contact before any combat or tile callbacks.
/// The other models use the simulation clock from this same unit step.
pub(super) enum StepStart {
    Projectile(crate::combat::EeCombatArcIn),
    Missile(i32),
    Movement(EeUnitsPmTick),
}

impl StepStart {
    pub(super) fn prepare(mut step: super::step::UnitStep<'_>, kind: Kind, action: u32) -> Self {
        match (kind, action) {
            (Kind::Projectile, 0) => Self::Projectile(step.launch_arc()),
            (Kind::Missile, 0) => Self::Missile(step.begin_flight()),
            _ => Self::Movement(EeUnitsPmTick::from_world(step.world)),
        }
    }

    #[cfg(not(test))]
    fn run(
        self,
        obj: u64,
        kind: Kind,
        full_step: Option<StepInputs>,
        recording: Option<&std::sync::Arc<crate::app::capture::Recording>>,
    ) {
        let mut host = super::pm_host::Game(recording);
        match self {
            // Neither flight model has an AfterStep operation.
            Self::Projectile(arc) => super::pm_flight::launch_projectile(&mut host, obj, arc),
            Self::Missile(time) => super::pm_flight::launch_missile(&mut host, obj, time),
            Self::Movement(mut t) => {
                t.trample_min = super::pm_flight::trample_min();
                let unit = host.view(obj);
                let mut context = Ctx { h: &mut host, t };
                match full_step {
                    Some(input) => step_action(&mut context, kind, unit, input),
                    None => step0(&mut context, kind, unit),
                }
            }
        }
    }
}

/// The kind's `Step0(unit)` alone (EE-SIM's missile sweep).
#[cfg(not(test))]
pub fn ee_units_pm_step0(kind: i32, obj: *mut std::ffi::c_void) {
    let Some(k) = Kind::from_index(kind) else { return };
    let (recording, start) = super::step::UnitStep::live(obj as u64, |step| {
        let recording = step.capture.then(|| step.world.shared.recording.clone());
        (recording, StepStart::prepare(step, k, 0))
    });
    start.run(obj as u64, k, None, recording.as_ref());
}

/// The kind's `ComputeRoll(unit, value)` (the airplane classes' death roll).
#[cfg(not(test))]
pub fn ee_units_pm_compute_roll(kind: i32, obj: *mut std::ffi::c_void, value: f32) -> f32 {
    let Some(k) = Kind::from_index(kind) else { return 0.0 };
    model_roll(&mut super::pm_host::Game(None), k, EeUnitsPmUnit { obj: obj as u64 }, value)
}

/// The twelve physics model singletons (the original's `gPhysicsModels[12]` of `new EEPM*`; game core round 27:
/// Rust's): an `EEPhysicsModel` is its kind, its only member (a `long`), so each is that kind's index here.
static MODELS: [Kind; 12] = [
    Kind::Land,
    Kind::Airplane,
    Kind::Helicopter,
    Kind::Hovercraft,
    Kind::Naval,
    Kind::SubmergedNaval,
    Kind::Projectile,
    Kind::Missile,
    Kind::Building,
    Kind::SeaAnimal,
    Kind::AirAnimal,
    Kind::Spaceship,
];

/// `gPhysicsModels[kind]`: the kind's singleton (an `EEPhysicsModel*`, never written; `EEUnitClass::mPhysicsModel`
/// points at one), NULL past the twelve.
pub fn ee_units_pm_model(kind: i32) -> *mut std::ffi::c_void {
    MODELS.get(kind as usize).map_or(std::ptr::null_mut(), |m| std::ptr::from_ref(m).cast_mut().cast())
}

/// Resolves a physics model singleton address (`ee_units_pm_model`) back to its kind index without dereferencing.
pub fn model_kind_of_raw(raw: usize) -> Option<i32> {
    let base = MODELS.as_ptr() as usize;
    let offset = raw.checked_sub(base)?;
    let stride = std::mem::size_of::<Kind>();
    if offset % stride != 0 {
        return None;
    }
    MODELS.get(offset / stride).map(|&k| k as i32)
}

/// `class->mPhysicsModel->Step(unit)`: the step of the class's model (its kind, the singleton's member).
#[cfg(not(test))]
pub fn step_of_class(class: u64, unit: u64) {
    use super::step::UnitStep;
    let Some((key, kind, input, recording, start)) = UnitStep::live(unit, |step| {
        let (kind, input) = StepInputs::for_class(step.world, class, unit)?;
        let recording = step.capture.then(|| step.world.shared.recording.clone());
        Some((step.key, kind, input, recording, StepStart::prepare(step, kind, input.action)))
    }) else {
        return;
    };
    start.run(unit, kind, Some(input), recording.as_ref());
    if let Some(owner) = recording {
        if let Some(out) = UnitStep::live(unit, |step| {
            if step.key != key {
                return None;
            }
            step.note_physics(kind as u32, input.action)
        }) {
            crate::units::pm_note::publish(out, owner);
        }
    }
}
