//! The physics models' host over simulation records and the effect manager.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::unit_ids::EEUnitGoalKind;
use crate::units::rust_goal::GoalAction;
use crate::units::unit_queries::UnitQueries;
use ee_base::math::types::{Ge3DPlane, Ge3DPoint, GeOrientation, GeTransformation};

use crate::app::capture_record;
use crate::combat::{flight::EeCombatFlightIn, EeCombatArcIn};

use crate::units::eu_hit::game::run_take_hit;
use crate::units::host_fwd::with_unit_and_class;
use crate::units::pm::{EeUnitsPmClass, EeUnitsPmStats, EeUnitsPmTick, EeUnitsPmTile, EeUnitsPmUnit, PmHost};
use crate::units::pm_flight::{self, FlightHost};
use crate::units::rec::with_unit_class;
use crate::world::effects::{EffectPlace, EffectRequest, Provider};
use crate::world::view::UnitView;

const GRAPHIC_EFFECT_LAND_RIPPLE: u32 = 13;
/// a gate's `mCommand->mType` that leaves it open
const GATE_OPEN_COMMAND: u32 = 0x3a99;
/// `kUnitCategoryGate`
const CATEGORY_GATE: u64 = 0x19;

/// Copy the manager and class link together. The renderer can immediately
/// refresh another effect or create several new ones, so call it after the read.
fn class_effect(unit: u64, slot: usize) -> (Provider, u64) {
    with_unit_and_class(unit, |world, _, class| {
        (world.shared.effects, class.map_or(0, |class| class.effect_handle(slot)))
    })
    .unwrap_or_default()
}

pub(super) fn impact_decal(unit: u64, at: Ge3DPoint) {
    let (effects, graphic_effect) = class_effect(unit, CLASS_EFFECT_SHELL_HOLE);
    if graphic_effect != 0 {
        effects.create(&EffectRequest { graphic_effect, place: EffectPlace::ImpactDecal { at } });
    }
}

/// Copy a prepared call from the same generation as the unit's goal link.
/// Its handler can replace or release the goal, so invoke it after the read.
fn current_call(
    unit: u64,
    kind: Option<EEUnitGoalKind>,
    action: GoalAction,
) -> Option<crate::units::goal_obj::GoalCall> {
    UnitQueries { unit, class: 0 }.inspect_target(|target| {
        let goal = target.current_goal();
        (goal.handle != 0 && kind.is_none_or(|kind| goal.is_kind(kind))).then(|| goal.prepare(action))
    })
}

/// The unit's `GetModel()->GetNumParts()` (the update host's turret test reads it too: uai_fwd_view.rs).
pub(crate) fn model_parts(obj: u64) -> i32 {
    let model = crate::units::host_fwd::unit_model_state(obj);
    model.assets.graphics.turret_count(model.handle) as i32
}

/// `HasSwimAnimation()`: the unit can move on terrain kind 1 and its model has more than one frame of animation 2.
pub fn has_swim_animation(obj: u64) -> bool {
    if !Game(None).can_move_on_terrain(obj, 1) {
        return false;
    }
    let model = crate::units::host_fwd::unit_model_state(obj);
    model.assets.graphics.fields(model.handle).is_some_and(|g| g.mFrameCounts[2] > 1)
}

/// `kTerrainDeepWater`
const TERRAIN_DEEP_WATER: i64 = 1;

/// `IsSwimming()`: it has a swim animation, stands on deep water and cruises above the ground.
pub(crate) fn is_swimming_in(w: &crate::World, obj: u64) -> bool {
    let Some(u) = crate::units::rec::unit_in(w, obj) else { return false };
    let Some(c) = u.unit.mUnitClass.and_then(|id| w.class(id)) else { return false };
    let stats = w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats));
    if !crate::units::cls_answers::can_move_on_terrain(&c.fields, stats.map(|s| &s.fields), 1) {
        return false;
    }
    let model = crate::units::host_fwd::UnitModel::linked(w, Some(u));
    if !model.assets.graphics.fields(model.handle).is_some_and(|g| g.mFrameCounts[2] > 1) {
        return false;
    }
    let deep = u
        .rts
        .mTile
        .and_then(|pos| w.map()?.tile_at_pos(pos))
        .is_some_and(|t| i64::from(t.terrain_type()) == TERRAIN_DEEP_WATER);
    if !deep {
        return false;
    }
    let m = &u.physical_model.location.m;
    let z = crate::units::rec::MapSource::terrain(0).select(w).expect("terrain map").terrain.mesh_z(m[0][3], m[1][3]);
    c.fields.mCruiseAltitude > z
}

pub fn is_swimming(obj: u64) -> bool {
    if !has_swim_animation(obj) {
        return false;
    }
    let (deep, cruise, at) = with_unit_and_class(obj, |w, u, cls| {
        let deep = u
            .rts
            .mTile
            .and_then(|pos| w.map()?.tile_at_pos(pos))
            .is_some_and(|t| i64::from(t.terrain_type()) == TERRAIN_DEEP_WATER);
        let cruise = cls.map_or(0., |c| c.fields.mCruiseAltitude);
        let m = &u.physical_model.location.m;
        (deep, cruise, [m[0][3], m[1][3]])
    })
    .unwrap_or_default();
    deep && cruise > crate::terrain::ground::mesh_z(at[0], at[1])
}

/// The class's effects (`GetEffects()` indexes): the death, splash and shell hole effects
const CLASS_EFFECT_DEATH: usize = 1;
const CLASS_EFFECT_SPLASH: usize = 8;
const CLASS_EFFECT_SHELL_HOLE: usize = 26;

/// `f` over the view of the live unit `obj` (the physics model's caller holds the world).
fn with_unit<R: Default>(obj: u64, f: impl FnOnce(&UnitView<'_>) -> R) -> R {
    crate::world::RecordRead::scope(|t| match crate::units::rec::unit_view(t, obj) {
        Some(u) => f(&u),
        None => R::default(),
    })
}

/// The unit's `mUnitClass` (0: none).
fn class_of(obj: u64) -> u64 {
    crate::units::rec::unit_class_handle(obj)
}

/// `unit->IsPassableBy(obj)` (a unit's virtual).
pub(crate) fn passable_by(unit: u64, obj: u64) -> bool {
    // SAFETY: the caller's contract: live units
    crate::units::unit_calls::game::is_passable_by(unit, obj)
}

fn flat(t: &GeTransformation) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for r in 0..4 {
        out[r * 4..r * 4 + 4].copy_from_slice(&t.m[r]);
    }
    out
}

fn point(p: [f32; 3]) -> Ge3DPoint {
    Ge3DPoint { x: p[0], y: p[1], z: p[2] }
}

/// The game's host: the C++ functions.
pub struct Game<'a>(pub(super) Option<&'a std::sync::Arc<crate::app::capture::Recording>>);

impl PmHost for Game<'_> {
    fn collapse_pose(&mut self, obj: u64, step: f32, epsilon: f32) -> (GeTransformation, bool) {
        let (original, kind, gate, random) = crate::units::unit_queries::UnitQueries { unit: obj, class: 0 }
            .inspect_link(|world, unit| {
                let class = unit.and_then(|u| world.class(u.unit.mUnitClass?));
                (
                    unit.map(|u| u.physical_model.location).unwrap_or_default(),
                    class.map_or(0, |c| c.fields.mUnitType),
                    class.is_some_and(|c| c.fields.mCategory == super::pm::CATEGORY_GATE),
                    world.shared.random.clone(),
                )
            });
        (super::pm_ground::collapse_pose(original, kind, step, epsilon, || random.generate()), gate)
    }
    fn noting(&mut self) -> bool {
        self.0.is_some()
    }
    fn note(&mut self, kind: u32, id: u32, words: &[u32]) {
        if let Some(owner) = self.0 {
            owner.unit_notes().state(kind, id, words);
        }
    }
    fn view(&mut self, obj: u64) -> EeUnitsPmUnit {
        EeUnitsPmUnit { obj }
    }
    fn with_cx(&mut self, obj: u64, f: &mut dyn FnMut(&crate::units::unit_fields::EeUnitsComplexUnitFields)) {
        crate::units::rec::with_unit(obj, |u| f(&u.complex));
    }
    fn with_cx_mut(&mut self, obj: u64, f: &mut dyn FnMut(&mut crate::units::unit_fields::EeUnitsComplexUnitFields)) {
        if obj == 0 {
            return;
        }
        crate::units::step::UnitStep::live(obj, |step| {
            if let Some(unit) = step.key.and_then(|id| step.world.units_mut().get_mut(id)) {
                f(&mut unit.complex);
            }
        });
    }
    fn step_inputs(&mut self, obj: u64) -> crate::units::pm::StepInputs {
        read_unit(obj, crate::units::pm::StepInputs::from_unit).unwrap_or_default()
    }
    fn rts_summary(&mut self, obj: u64) -> (u32, i32, i32) {
        crate::units::rec::with_unit(obj, |u| (u.rts.mUnitID as u32, u.rts.mTileX as i32, u.rts.mTileY as i32))
            .unwrap_or((0, 0, 0))
    }
    fn hit_points(&mut self, obj: u64) -> i64 {
        crate::units::rec::with_unit(obj, |u| u.unit.mHitPoints as i64).unwrap_or(0)
    }
    fn class(&mut self, obj: u64) -> EeUnitsPmClass {
        with_unit_class(obj, |_, class| {
            let f = &class.fields;
            let b = |v: bool| u8::from(v);
            EeUnitsPmClass {
                category: f.mCategory,
                unit_type: f.mUnitType,
                air_traffic_type: f.mAirTrafficType,
                tile_size: f.mTileSize as i32,
                pitches_with_terrain: b(f.mPitchesWithTerrain),
                rolls_with_terrain: b(f.mRollsWithTerrain),
                fires_broadside: b(f.mFiresBroadside),
                is_melee: b(f.mIsMelee),
                has_splash_effect: b(class.effect_handle(CLASS_EFFECT_SPLASH) != 0),
                has_death_effect: b(class.effect_handle(CLASS_EFFECT_DEATH) != 0),
                has_shell_hole_effect: b(class.effect_handle(CLASS_EFFECT_SHELL_HOLE) != 0),
                cruise_altitude: f.mCruiseAltitude,
                slope_penalty: f.mSlopeSpeedPenalty,
                bob_pitch: f.mBobPitch,
                bob_height: f.mBobHeight,
                scale: f.mScale,
                max_velocity: f.mMaxVelocity,
                max_roll: f.mMaxRoll,
                inner_collision_sphere: f.mInnerCollisionSphere,
                facing_offset: f.mFacingOffset,
                angular_acceleration: f.mAngularAcceleration,
                max_angular_velocity: f.mMaxAngularVelocity,
            }
        })
        .unwrap_or_default()
    }
    fn stats(&mut self, obj: u64) -> EeUnitsPmStats {
        with_unit(obj, |u| {
            let Some(stats) = u.stats() else { return EeUnitsPmStats::default() };
            let f = &stats.upgrade().fields;
            EeUnitsPmStats {
                max_velocity: f.mMaxVelocity,
                acceleration: f.mAcceleration,
                angular_acceleration: f.mAngularAcceleration,
                max_angular_velocity: f.mMaxAngularVelocity,
                scale: f.mScale,
            }
        })
    }
    fn location(&mut self, obj: u64) -> GeTransformation {
        read_unit(obj, |u| u.physical_model.location).unwrap_or_default()
    }
    fn set_transformation(&mut self, obj: u64, t: &GeTransformation) {
        crate::units::u12a_small::game::set_transformation_of(obj, &t.m, true);
    }
    fn refresh_transformation(&mut self, obj: u64) {
        // `SetTransformation(mPhysicalModel.GetLocation(), true)`: the member itself (the body reads it after moving)
        let t = PmHost::location(self, obj);
        self.set_transformation(obj, &t)
    }
    fn set_location(&mut self, obj: u64, t: &GeTransformation) {
        // `mPhysicalModel.SetLocation(transformation)`
        crate::units::uc_body::EditTarget::Direct(obj).set_transform(t.m);
    }
    fn set_location_point(&mut self, obj: u64, p: Ge3DPoint) {
        // `SetLocation(GE3DPoint(x, y, z), true)`
        crate::units::u12a_small::game::cu_set_location(obj, p.x, p.y, p.z, true);
    }
    fn set_location_xy(&mut self, obj: u64, x: f32, y: f32) {
        crate::units::u12a_small::set_location_xy(&mut crate::units::cu_body::game::Game::default(), obj, x, y, true);
    }
    fn update_tile(&mut self, obj: u64, t: &GeTransformation) {
        crate::units::uu_body::game::update_tile(obj, &t.m);
    }
    fn carrier_scale(&mut self, obj: u64, z: f32, animal: bool) {
        super::step::UnitStep::live(obj, |step| step.scale_on_carrier(z, animal));
    }
    fn angular_velocity(&mut self, obj: u64) -> GeOrientation {
        read_unit(obj, |u| u.complex.mAngularVelocity).unwrap_or_default()
    }
    fn steer(&mut self, obj: u64, rate: GeOrientation, facing: Option<GeOrientation>) {
        super::step::UnitStep::live(obj, |step| step.steer(rate, facing));
    }
    fn orientation(&mut self, obj: u64) -> GeOrientation {
        read_unit(obj, |u| u.complex.mOrientation).unwrap_or_default()
    }
    fn set_orientation(&mut self, obj: u64, o: GeOrientation) {
        super::step::UnitStep::live(obj, |step| {
            if let Some(u) = step.key.and_then(|id| step.world.units_mut().get_mut(id)) {
                u.complex.mOrientation = o;
            }
        });
    }
    fn motion(&mut self, obj: u64) -> crate::units::pm::MotionSample {
        with_unit_and_class(obj, crate::units::pm::MotionSample::read).unwrap_or_default()
    }
    fn steady_turn_inputs(&mut self, obj: u64) -> crate::units::pm::SteadyTurnInputs {
        with_unit(obj, |u| {
            let (accel, max) = u.stats().map_or((0., 0.), |s| {
                let f = &s.upgrade().fields;
                (f.mAngularAcceleration, f.mMaxAngularVelocity)
            });
            let cx = u.complex_fields();
            crate::units::pm::SteadyTurnInputs {
                accel,
                max,
                rate: cx.mAngularVelocity.yaw,
                order: cx.mCurrentPhysicsOrder,
                command: u.command_type(),
                location: GeTransformation { m: u.transform() },
            }
        })
    }
    fn turn_input(&mut self, obj: u64, facing: bool) -> crate::units::physics::EeUnitsTurnIn {
        with_unit_and_class(obj, |w, u, cls| pm_flight::turn_input_in(w, u, cls, facing))
            .unwrap_or(crate::units::physics::EeUnitsTurnIn { use_facing: u8::from(facing), ..Default::default() })
    }
    fn speed_input(&mut self, obj: u64, helicopter: bool) -> crate::units::physics::EeUnitsSpeedIn {
        with_unit_and_class(obj, |w, u, cls| pm_flight::speed_input_in(w, u, cls, helicopter)).unwrap_or_default()
    }
    // the waypoints: Rust's list (waypoints.rs); `obj` is the model's live complex unit
    fn waypoint_leg(&mut self, obj: u64) -> Option<(GeTransformation, Ge3DPoint)> {
        read_unit(obj, |u| {
            let next = u.waypoints.as_deref()?.front()?;
            Some((u.physical_model.location, point(next.location)))
        })
        .flatten()
    }
    fn waypoint_count(&mut self, obj: u64) -> i32 {
        read_unit(obj, |u| u.waypoints.as_deref().map_or(0, |w| w.len() as i32)).unwrap_or(0)
    }
    fn next_waypoint(&mut self, obj: u64) -> Option<Ge3DPoint> {
        read_unit(obj, |u| u.waypoints.as_deref()?.front().map(|wp| point(wp.location))).flatten()
    }
    fn first_waypoint_z(&mut self, obj: u64) -> f32 {
        read_unit(obj, |u| u.waypoints.as_deref().and_then(|w| w.front()).map_or(0.0, |wp| wp.location[2]))
            .unwrap_or(0.0)
    }
    fn path_length(&mut self, obj: u64, io: &mut f32) {
        if let Some((_, l)) = read_unit(obj, |u| u.waypoints.as_deref().and_then(|w| w.path_start())).flatten() {
            *io = l;
        }
    }
    fn path_start(&mut self, obj: u64) -> Ge3DPoint {
        // the list's start (the origin for an empty list)
        read_unit(obj, |u| {
            u.waypoints.as_deref().and_then(|w| w.path_start()).map_or(Ge3DPoint::default(), |(p, _)| point(p))
        })
        .unwrap_or_default()
    }
    fn command_type(&mut self, obj: u64) -> u32 {
        with_unit(obj, |u| u.command_type())
    }
    fn model_parts(&mut self, obj: u64) -> i32 {
        model_parts(obj)
    }
    fn frame_time(&mut self, obj: u64, animation: u32) -> u32 {
        // `GetModel()->mFrameTimes[animation]`
        let model = crate::units::host_fwd::unit_model_state(obj);
        model.assets.graphics.fields(model.handle).map_or(0, |g| g.mFrameTimes[animation as usize] as u32)
    }
    fn tile_of(&mut self, obj: u64) -> u64 {
        crate::units::rec::TileSource::Unit(obj).handle()
    }
    fn goal_kind(&mut self, unit: u64) -> u8 {
        UnitQueries { unit, class: 0 }.inspect_target(|t| t.current_goal().record.map_or(0, |g| g.kind))
    }
    fn attack_target(&mut self, unit: u64) -> u64 {
        UnitQueries { unit, class: 0 }.inspect_target(|t| {
            let goal = t.current_goal();
            match goal.record.map(|g| &g.state) {
                Some(crate::world::GoalKind::AttackUnit(a)) if goal.is_kind(EEUnitGoalKind::kGoalAttackUnit) => {
                    a.target
                }
                _ => 0,
            }
        })
    }
    fn heal_target(&mut self, unit: u64) -> u64 {
        UnitQueries { unit, class: 0 }.inspect_target(|t| {
            let goal = t.current_goal();
            match goal.record.map(|g| &g.state) {
                Some(crate::world::GoalKind::Heal(h)) if goal.is_kind(EEUnitGoalKind::kGoalHealUnit) => h.target,
                _ => 0,
            }
        })
    }
    fn is_cast_goal(&mut self, unit: u64) -> bool {
        UnitQueries { unit, class: 0 }.inspect_target(|t| t.current_goal().is_kind(EEUnitGoalKind::kGoalCastCalamity))
    }
    fn goal_location(&mut self, obj: u64) -> Ge3DPoint {
        let [x, y, z] = current_call(obj, None, GoalAction::Location).map_or([0.; 3], |call| call.location());
        Ge3DPoint::new(x, y, z)
    }
    fn calamity_target_location(&mut self, obj: u64) -> Ge3DPoint {
        let [x, y, z] = current_call(obj, Some(EEUnitGoalKind::kGoalCastCalamity), GoalAction::CalamityTargetLocation)
            .map_or([0.; 3], |call| call.location());
        Ge3DPoint::new(x, y, z)
    }
    fn goal_facing(&mut self, unit: u64, yaw: &mut f32) -> bool {
        let Some(movement) = (UnitQueries { unit, class: 0 }).inspect_target(|t| t.current_goal().movement()) else {
            return false;
        };
        *yaw = movement.yaw;
        true
    }
    fn gather_resource(&mut self, obj: u64) -> u64 {
        current_call(obj, Some(EEUnitGoalKind::kGoalGather), GoalAction::GatherFields)
            .map_or(0, |call| call.invoke((0, 0)) as u64)
    }
    fn build_target(&mut self, obj: u64) -> u64 {
        current_call(obj, Some(EEUnitGoalKind::kGoalBuildRepair), GoalAction::BuildFields)
            .map_or(0, |call| call.invoke((0, 0)) as u64)
    }
    fn resource_type(&mut self, unit: u64) -> u32 {
        with_unit(unit, |u| u.resource_type() as u32)
    }
    fn unit_complex(&mut self, unit: u64) -> u64 {
        crate::units::rec::complex_handle(unit)
    }
    fn unit_tile(&mut self, unit: u64) -> (i32, i32) {
        with_unit(unit, |u| {
            let (x, y) = u.tile_xy();
            (x as i32, y as i32)
        })
    }
    fn unit_category(&mut self, unit: u64) -> u32 {
        with_unit_class(unit, |_, c| c.fields.mCategory).unwrap_or(0)
    }
    fn flies_over(&mut self, unit: u64) -> bool {
        with_unit_class(unit, |_, c| {
            crate::units::cls_dispatch::flies_over(c.fields.mCategory as usize, c.fields.mDomains)
        })
        .unwrap_or(false)
    }
    fn has_arrived(&mut self, obj: u64, distance: f32) -> bool {
        crate::units::ucn_noted::ee_units_ucn_has_arrived(obj, distance)
    }
    fn is_swimming(&mut self, obj: u64) -> bool {
        is_swimming(obj)
    }
    fn place_on_ground(&mut self, obj: u64, p: Ge3DPoint) {
        crate::units::cu_more::place_on_ground(&mut crate::units::cu_body::game::Game::default(), obj, [p.x, p.y, p.z]);
    }
    fn height_at(&mut self, obj: u64, p: Ge3DPoint) -> f32 {
        crate::units::ucn_noted::ee_units_ucn_height_at(class_of(obj), obj, p.x, p.y, p.z)
    }
    fn set_animation(&mut self, obj: u64, a: i32, b: i32, paused: bool) {
        crate::units::cu_body::set_animation(
            &mut crate::units::cu_body::game::Game::default(),
            obj,
            a as i64,
            b as i64,
            paused,
        );
    }
    fn set_blocking_unit(&mut self, obj: u64, blocker: u64) {
        crate::units::cu_world::set_blocking_unit(
            &mut crate::units::cu_body::game::Game::default(),
            obj,
            blocker as u64,
        );
    }
    fn clear_goal_queue(&mut self, obj: u64) {
        crate::units::cu_misc::clear_goal_queue(&mut crate::units::cu_body::game::Game::default(), obj, 0);
    }
    fn start_action(&mut self, obj: u64, action: i32) {
        crate::units::cu_body::start_action(&mut crate::units::cu_body::game::Game::default(), obj, action as i64);
    }
    fn action_changed(&mut self, obj: u64) {
        let class = class_of(obj);
        // SAFETY: the live unit and its class
        crate::units::uck_kinds::game::action_changed(class, obj);
    }
    fn can_stand_on(&mut self, obj: u64, x: i32, y: i32) -> bool {
        crate::units::uu_ffi::ee_units_uu_can_stand_on(x, y, obj) != 0
    }
    fn push_inputs(&mut self, obj: u64, other: u64) -> crate::units::pm::PushInputs {
        with_unit_and_class(obj, |world, unit, class| crate::units::pm::PushInputs::read(world, unit, class, other))
            .unwrap_or_default()
    }
    fn trample(&mut self, obj: u64, other: u64) {
        // the shared damage function (ee_combat damage.rs; combat.yaml trample_damage/_threshold), then the hit
        let mut amount: i32 = 0;
        // `EECombatComputeDamage(kDamageTrample, unit, other, mStats->GetAttack(), mUnitClass->mAmmoType,
        // mUnitClass->mWeapon, 0.0f, amount)`
        let (class, attack, ammo, weapon) = with_unit_and_class(obj, |w, u, cls| {
            let attack = w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)).map_or(0., |s| s.fields.mAttack);
            cls.map_or((0, attack, 0, 0), |c| (c.as_handle(), attack, c.fields.mAmmoType, c.fields.mWeapon))
        })
        .unwrap_or_default();
        let form = crate::combat::DAMAGE_TRAMPLE;
        let hit = crate::combat::cg_query::cgq_compute_damage(
            form,
            obj,
            other,
            class,
            attack,
            ammo,
            weapon,
            0.0,
            &mut amount,
        );
        if hit {
            let player = with_unit(obj, |u| u.player().map_or(0, |p| p.id()));
            run_take_hit((other, obj), amount as i64, player, 1);
        }
    }
    fn collision_motion(&mut self, obj: u64) -> crate::units::pm::CollisionMotion {
        with_unit_and_class(obj, crate::units::pm::CollisionMotion::from_unit).unwrap_or_default()
    }
    fn collision_at_rest(&mut self, obj: u64) -> bool {
        with_unit_and_class(obj, |w, u, class| {
            let cx = &u.complex;
            crate::units::pm::linear_rest(cx, class.map_or(0., |c| c.fields.mMaxVelocity))
                && cx.mAngularVelocity.yaw == 0.
                && !(class.is_some_and(|c| c.fields.mIsMelee)
                    && cx.mGoalState.is_some_and(|id| {
                        crate::units::goal_obj::goal_kind_at_in(w, id.to_raw() as usize)
                            == crate::units::pm::GOAL_ATTACK_UNIT
                    }))
        })
        .unwrap_or(true)
    }
    fn idle_shuffle(&mut self, obj: u64) -> bool {
        with_unit(obj, |u| u.command_type() == crate::units::pm::ACTION_IDLE && u.complex_fields().mAnimation == 0xd)
    }
    fn push_motion(
        &mut self,
        unit: u64,
        speed: f32,
        tick: &EeUnitsPmTick,
    ) -> (crate::units::motion::EeUnitsPushIn, crate::units::motion::EeUnitsPush) {
        crate::units::step::UnitStep::live(unit, |step| step.push_motion(speed, tick))
    }
    fn level_roll(&mut self, unit: u64, before: f32, elapsed: f32) -> f32 {
        crate::units::step::UnitStep::live(unit, |step| step.level_roll(before, elapsed))
    }
    fn contact_snapshot(&mut self, obj: u64) -> Vec<u64> {
        read_unit(obj, |u| u.contacts().to_vec()).unwrap_or_default()
    }
    fn after_step_inputs(&mut self, obj: u64) -> (f32, bool, bool) {
        read_unit(obj, |u| {
            let cx = &u.complex;
            let collidable = cx.mIsCollidable != 0;
            let needs_resolution = cx.mCollisionResolutionCount != 0. || (collidable && !u.contacts().is_empty());
            (cx.mRoll, collidable, needs_resolution)
        })
        .unwrap_or_default()
    }
    fn contact_count(&mut self, obj: u64) -> i32 {
        read_unit(obj, |u| u.contacts().len() as i32).unwrap_or(0)
    }
    fn contact_gate(&mut self, obj: u64) -> i32 {
        // 0 none, 1 a gate the unit collides with, 2 a closed gate
        let (category, gate, command) = with_unit(obj, |u| {
            let Some(class) = u.class() else { return (0, false, 0) };
            let gate = crate::units::cls_condition::class_kinds(&class.unit_class().fields)
                & crate::units::kinds::EE_CLASS_KIND_GATE
                != 0;
            (class.category(), gate, u.command_type())
        });
        if category != CATEGORY_GATE {
            return 0;
        }
        if gate && command != GATE_OPEN_COMMAND {
            return 2;
        }
        1
    }
    fn tile(&mut self, x: i32, y: i32) -> u64 {
        // `gWorld.mMap->GetTile(x, y)` (0 off the map)
        crate::units::rec::MapSource::Active(0)
            .read(|_, m| m.tile(x as u32 as i64, y as u32 as i64).map_or(0, |v| v.as_handle()))
            .unwrap_or(0)
    }
    fn tile_info(&mut self, tile: u64) -> EeUnitsPmTile {
        crate::units::rec::with_tile(tile, |v| EeUnitsPmTile {
            terrain_type: v.terrain_type() as i32,
            ai_value: v.ai_value(),
            height: v.height(),
        })
        .unwrap_or_default()
    }
    fn tile_units(&mut self, tile: u64) -> Vec<u64> {
        crate::units::host_fwd::with_tile(tile, crate::world::Tile::unit_snapshot).unwrap_or_default()
    }
    fn is_edge_tile(&mut self, x: i32, y: i32) -> bool {
        crate::units::rec::MapSource::terrain(0)
            .read(|_, m| crate::terrain::ground::is_edge_tile(&m.rts, x, y))
            .unwrap_or(false)
    }
    fn can_move_on_terrain(&mut self, obj: u64, terrain: i32) -> bool {
        with_unit_and_class(obj, |w, u, cls| {
            let Some(c) = cls else { return false };
            let stats = w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats));
            crate::units::cls_answers::can_move_on_terrain(&c.fields, stats.map(|s| &s.fields), terrain)
        })
        .unwrap_or(false)
    }
    fn passable_by(&mut self, unit: u64, obj: u64) -> bool {
        // SAFETY: the live units
        passable_by(unit, obj)
    }
    fn unbuilt_land_building(&mut self, unit: u64) -> bool {
        // `mUnitClass->IsLandBuilding() && !mComplexUnit->mIsBuilt`
        with_unit_and_class(unit, |w, u, cls| {
            cls.is_some_and(|c| crate::units::cls_dispatch::is_land_building(c.fields.mCategory as usize))
                && !u.unit.mComplexUnit.and_then(|id| w.units().get(id)).is_some_and(|linked| linked.complex.mIsBuilt)
        })
        .unwrap_or(false)
    }
    fn ground_point(&mut self, p: Ge3DPoint) -> Ge3DPoint {
        crate::units::rec::MapSource::terrain(0)
            .read(|_, m| crate::terrain::ground::ground_point(&m.terrain, &p))
            .expect("terrain map")
    }
    fn terrain_pitch(&mut self, t: &GeTransformation) -> f32 {
        crate::terrain::ground::terrain_tilt(
            crate::units::rec::MapSource::terrain(0),
            t,
            crate::terrain::ground::SlopeAxis::Pitch,
        )
    }
    fn terrain_roll(&mut self, t: &GeTransformation) -> f32 {
        crate::terrain::ground::terrain_tilt(
            crate::units::rec::MapSource::terrain(0),
            t,
            crate::terrain::ground::SlopeAxis::Roll,
        )
    }
    fn edge_planes(&mut self) -> [Ge3DPlane; 4] {
        // the terrain mesh's left, right, front and back planes (`GE3DPlane`: its point, its normal)
        crate::units::rec::MapSource::terrain(0)
            .read(|_, m| {
                let [front, back, left, right] = *m.terrain.planes();
                [left, right, front, back]
            })
            .expect("terrain map")
    }
    fn mesh_ground(&mut self, x: f32, y: f32) -> f32 {
        // the descending plane's floor: the mesh's height at the point, 0 off its tiles
        self.ground_point(Ge3DPoint::new(x, y, 0.0)).z
    }
    fn adjust_dive_depth(&mut self, obj: u64, io: &mut Ge3DPoint) {
        let p = [io.x, io.y, io.z];
        io.z = crate::units::uu_ffi::adjust_dive_depth(obj, p);
    }
    fn splash(&mut self, obj: u64, p: Ge3DPoint) {
        let (effects, graphic_effect) = class_effect(obj, CLASS_EFFECT_SPLASH);
        effects.create(&EffectRequest { graphic_effect, place: EffectPlace::Placed { at: p } });
    }
    fn death_effect(&mut self, obj: u64) {
        let (effects, graphic_effect) = class_effect(obj, CLASS_EFFECT_DEATH);
        effects.create(&EffectRequest {
            graphic_effect,
            place: EffectPlace::Unit { unit: obj, keeps_unit: false, tag_point: 0, goal_index: 0 },
        });
    }
    fn impact_decal(&mut self, obj: u64, p: Ge3DPoint) {
        impact_decal(obj, p)
    }
    fn record_arrival(&mut self, obj: u64, arrived: bool, ripple: Option<Ge3DPoint>) {
        let placement = super::step::UnitStep::live(obj, |step| {
            if let Some(unit) = step.key.and_then(|id| step.world.units_mut().get_mut(id)) {
                unit.complex.mHasArrived = arrived;
            }
            ripple.map(|at| (at, step.world.shared.graphic_effects.clone(), step.world.shared.effects))
        });
        if let Some((at, catalog, effects)) = placement {
            let graphic_effect = catalog.get(GRAPHIC_EFFECT_LAND_RIPPLE) as u64;
            effects.create(&EffectRequest { graphic_effect, place: EffectPlace::Placed { at } });
        }
    }
    fn carrier_tag_count(&mut self, carrier: u64) -> i32 {
        // the carrier's tag points of its animation (pm_air.rs's deck walk): their count, -1 without a list
        let m = crate::units::host_fwd::unit_model_state(carrier);
        let part = m.assets.graphics.part(m.handle, m.animation, crate::geom::graphic::Tags::Count);
        part.tag_count.map_or(-1, |n| n as i32)
    }
    fn carrier_tag(&mut self, carrier: u64, index: i32) -> Ge3DPoint {
        let m = crate::units::host_fwd::unit_model_state(carrier);
        let part = m.assets.graphics.part(m.handle, m.animation, crate::geom::graphic::Tags::Weapon);
        let Some(&tag) = part.points.get(index as usize) else { return Ge3DPoint::default() };
        let Some((mut location, scale, frame)) = with_unit_and_class(carrier, |world, u, _| {
            let stats = crate::ids::StatsHandle::opt_u64(u.unit.mStats);
            let scale = world.upgrade(stats).map_or(0.0, |s| s.fields.mScale);
            (u.physical_model.location, scale, u.physical_model.frame)
        }) else {
            return Ge3DPoint::default();
        };
        crate::geom::graphic::scale(&mut location, scale);
        location.apply_point(m.assets.models.tag_chain(tag, frame).offset())
    }
    fn route_dock_waypoint(&mut self, obj: u64, orientation: GeOrientation) {
        let class = crate::units::step::UnitStep::live(obj, |step| step.orient_on_deck(orientation));
        crate::units::ucn_noted::ee_units_ucn_route_dock_waypoint(class, obj)
    }
    fn home_base(&mut self, obj: u64) -> crate::units::pm::HomeBase {
        crate::units::player_units::UnitQuery::Unit(obj).read(crate::units::pm::HomeBase::read).unwrap_or_default()
    }
    fn collapse(&mut self, obj: u64, transform: &GeTransformation, gate: bool) -> Option<[u64; 2]> {
        crate::units::step::UnitStep::live(obj, |step| step.collapse(transform, gate))
    }
    fn projectile_step0(&mut self, obj: u64) {
        pm_flight::projectile_step0(self, obj)
    }
    fn projectile_step2(&mut self, obj: u64) {
        pm_flight::projectile_step2(self, obj)
    }
    fn missile_step0(&mut self, obj: u64) {
        pm_flight::missile_step0(self, obj)
    }
}

fn read_unit<R>(obj: u64, f: impl FnOnce(&crate::world::unit::Unit) -> R) -> Option<R> {
    crate::units::rec::with_unit(obj, f)
}

/// The projectile's and the missile's reads and writes (pm_flight.rs).
impl FlightHost for Game<'_> {
    fn begin_flight(&mut self, obj: u64) -> i32 {
        super::step::UnitStep::live(obj, |mut step| step.begin_flight())
    }
    fn launch_arc(&mut self, obj: u64) -> EeCombatArcIn {
        super::step::UnitStep::live(obj, |step| step.launch_arc())
    }
    fn launch_origin(&mut self, obj: u64) -> ([f32; 3], f32) {
        read_unit(obj, |u| {
            let p = u.complex.mProjectileStart;
            ([p.x, p.y, p.z], u.complex.mOrientation.yaw)
        })
        .unwrap_or_default()
    }
    fn projectile_motion(&mut self, obj: u64) -> EeCombatFlightIn {
        super::unit_queries::UnitQueries { unit: obj, class: 0 }.inspect_link(|world, unit| {
            let step = EeUnitsPmTick::from_world(world).tick_seconds;
            let Some(u) = unit else { return EeCombatFlightIn { step, ..Default::default() } };
            let class = u.unit.mUnitClass.and_then(|id| world.class(id));
            EeCombatFlightIn {
                location: flat(&u.physical_model.location),
                gravity: class.map_or(0., |c| c.fields.mAcceleration),
                step,
                speed: u.complex.mVelocity,
                ..Default::default()
            }
        })
    }
    fn move_missile(
        &mut self,
        obj: u64,
        target: Option<[f32; 3]>,
    ) -> (EeCombatFlightIn, crate::combat::flight::EeCombatFlightOut) {
        crate::units::step::UnitStep::live(obj, |step| {
            let seconds = EeUnitsPmTick::from_world(step.world).tick_seconds;
            step.move_missile(seconds, target)
        })
    }
    fn ground_z(&mut self, p: [f32; 3]) -> f32 {
        self.ground_point(point(p)).z
    }
    fn drop_target(&mut self, obj: u64) -> [f32; 3] {
        let mut p = [0.0f32; 3];
        // `EECombatFindDropLocation(unit, NULL, p)`
        // SAFETY: the live unit; this side's point
        // SAFETY: live unit on the simulation thread
        crate::combat::cg_query::ee_units_cgq_find_drop_location(obj, 0, &mut p);
        p
    }
    fn update_tile(&mut self, obj: u64, m: &[f32; 16]) {
        let matrix = std::array::from_fn(|r| std::array::from_fn(|c| m[4 * r + c]));
        crate::units::uu_body::game::update_tile(obj, &matrix);
    }
    fn capture(&mut self, tag: u32, input: &[u8], output: &[u8]) {
        let Some(owner) = self.0 else { return };
        let mut r = capture_record::Record::for_recording(tag, owner.clone());
        r.bytes(input);
        r.bytes(output);
        r.commit();
    }
}
