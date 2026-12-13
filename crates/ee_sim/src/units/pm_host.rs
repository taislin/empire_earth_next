//! The physics models' host in the game. Game core round 27: the unit's, goals', class's and combat's calls are
//! answered here over ee_sim's own bodies and records (EEPhysics.cpp's `ee_units_pm_host_*` C++ is gone); the map's,
//! the terrain mesh's, the effects' and the carrier's tag points are ee_game's (`ee_units_pm_host_*` in ee_game
//! pm_host.rs: ee_sim reaches no render code). Absent from a test binary.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use ee_base::math::types::{Ge3DPlane, Ge3DPoint, GeOrientation, GeTransformation};

use crate::app::capture_record;
use crate::units::cls_dispatch::{EE_UNITS_BODY_FLIES_OVER, EE_UNITS_BODY_IS_LAND_BUILDING};
use crate::units::cu_body::{EE_UNITS_CU_DO_SET_ANIMATION, EE_UNITS_CU_DO_START_ACTION};
use crate::units::cu_misc::EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE;
use crate::units::cu_more::EE_UNITS_CUM_DO_PLACE_ON_GROUND;
use crate::units::cu_world::EE_UNITS_CU_DO_SET_BLOCKING_UNIT;
use crate::units::eu_hit::game::run_take_hit;
use crate::units::host_fwd::{with_unit_and_class, with_world_unit};
use crate::units::pm::{EeUnitsPmClass, EeUnitsPmStats, EeUnitsPmTick, EeUnitsPmTile, EeUnitsPmUnit, PmHost};
use crate::units::pm_flight::{self, FlightHost};
use crate::units::pm_note;
use crate::units::rec::with_unit_class;
use crate::units::u12a_small::game::ee_units_cu_tiny as cu_tiny;
use crate::units::u12a_small::EE_UNITS_CU_T_DO_SET_LOCATION_XY;
use crate::units::uck_kinds::game::ee_units_uck_call as uck_call;
use crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED;
use crate::units::unit_calls::game::ee_units_unit_call as unit_call;
use crate::units::unit_calls::EE_UNITS_VC_IS_PASSABLE_BY;
use crate::world::view::UnitView;

/// The goal asks ([`goal_ask`]): the attack goal's cast and target, the heal goal's cast and target, the gather goal's
/// resource, the build goal's target, the cast-calamity goal's cast and target location, the goal's location, whether
/// it has a location (a location or heal goal) and its yaw
const ASK_ATTACK_CAST: i32 = 0;
const ASK_ATTACK_TARGET: i32 = 1;
const ASK_HEAL_CAST: i32 = 2;
const ASK_HEAL_TARGET: i32 = 3;
const ASK_GATHER_RESOURCE: i32 = 4;
const ASK_BUILD_TARGET: i32 = 5;
const ASK_CAST_CALAMITY: i32 = 6;
const ASK_CALAMITY_LOCATION: i32 = 7;
const ASK_LOCATION: i32 = 8;
const ASK_HAS_LOCATION: i32 = 9;
const ASK_YAW: i32 = 10;
/// The goals' kinds (`kGoalGather`, `kGoalBuildRepair`)
const GOAL_GATHER: u8 = 6;
const GOAL_BUILD_REPAIR: u8 = 4;
/// `ee_units_pm_host_effect`'s: the class's splash at the point, its death effect, the impact decal, the land ripple
const EFFECT_SPLASH: i32 = 0;
const EFFECT_DEATH: i32 = 1;
const EFFECT_DECAL: i32 = 2;
const EFFECT_RIPPLE: i32 = 3;
/// `ee_units_pm_host_mesh`'s: the mesh's tile at the point's floors is valid; its height at the point
const MESH_VALID: i32 = 0;
const MESH_Z: i32 = 1;
/// a gate's `mCommand->mType` that leaves it open
const GATE_OPEN_COMMAND: u32 = 0x3a99;
/// `kUnitCategoryGate`
const CATEGORY_GATE: u64 = 0x19;

/// An effect at the point (`EFFECT_*`).
fn effect(which: i32, obj: u64, p: Ge3DPoint) {
    (crate::host::game().ee_units_pm_host_effect)(which, obj, &[p.x, p.y, p.z])
}

/// `ee_units_pm_host_carrier`'s: the carrier's tag point list (0: none), the list's count, its location scaled by its
/// stats, a tag point at its frame
const CARRIER_TAGS: i32 = 0;
const CARRIER_TAG_COUNT: i32 = 1;
const CARRIER_SCALE: i32 = 2;
const CARRIER_POINT: i32 = 3;

fn carrier_op(which: i32, of: u64, index: i32, m: Option<&mut [f32; 16]>, out: Option<&mut [f32; 3]>) -> u64 {
    (crate::host::game().ee_units_pm_host_carrier)(which, of, index, m, out)
}

/// A goal's kind (`mKind`; the goal is live).
fn goal_kind_of(goal: u64) -> u8 {
    crate::units::goal_obj::goal_kind_at(goal as usize)
}

/// The goal ask `which` (`ASK_*`) of `goal` (the unit's `mGoalState`, or a cast an ask answered); a point ask's
/// point in `out`. The C++ was `EEAttackUnitCast`, `GetAttackTarget()`, `EEHealGoalCast`, `GetHealTarget()`,
/// `GetGatherResource()`, `GetBuildTarget()`, `EECastCalamityGoalCast`, `GetCalamityTargetLocation`,
/// `GetGoalLocation`, `EEGoalHasLocation`, the location's yaw.
fn goal_ask(which: i32, goal: u64, out: &mut [f32; 3]) -> u64 {
    use crate::unit_ids::EEUnitGoalKind as K;
    let cast = |kind: K| if goal != 0 && goal_kind_of(goal) == kind as u8 { goal } else { 0 };
    let fields = |op: i32| crate::units::goal_obj::invoke(goal, op, (0, 0)) as u64;
    let point = |op: i32, seed: bool, out: &mut [f32; 3]| {
        let mut io = crate::units::rust_goal::EeUnitsGoalIo::default();
        if seed {
            io.f[..3].copy_from_slice(out);
        }
        crate::units::goal_obj::invoke_io(goal, op, (0, 0), &mut io);
        out.copy_from_slice(&io.f[..3]);
        0
    };
    match which {
        ASK_ATTACK_CAST => cast(K::kGoalAttackUnit),
        ASK_ATTACK_TARGET => crate::combat::goal_attack::ee_combat_attack_of(goal).target,
        ASK_HEAL_CAST => cast(K::kGoalHealUnit),
        ASK_HEAL_TARGET => crate::combat::goal_heal::ee_combat_heal_target(goal),
        ASK_GATHER_RESOURCE => fields(crate::units::rust_goal::EE_UNITS_GOAL_GATHER_FIELDS),
        ASK_BUILD_TARGET => fields(crate::units::rust_goal::EE_UNITS_GOAL_BUILD_FIELDS),
        ASK_CAST_CALAMITY => cast(K::kGoalCastCalamity),
        ASK_CALAMITY_LOCATION => point(crate::units::rust_goal::EE_UNITS_GOAL_CALAMITY_TARGET_LOCATION, false, out),
        ASK_LOCATION => point(crate::units::rust_goal::EE_UNITS_GOAL_LOCATION, true, out),
        ASK_HAS_LOCATION => {
            let k = if goal != 0 { goal_kind_of(goal) } else { 0 };
            u64::from(goal != 0 && (k == K::kGoalLocation as u8 || k == K::kGoalHealUnit as u8))
        }
        _ => {
            out[0] = crate::units::goal_calls::ee_units_goal_location_yaw_any(goal);
            0
        }
    }
}

fn goal(which: i32, goal: u64) -> u64 {
    goal_ask(which, goal, &mut [0.0; 3])
}

fn goal_point(which: i32, goal: u64) -> Ge3DPoint {
    let mut p = [0.0f32; 3];
    goal_ask(which, goal, &mut p);
    point(p)
}

/// A complex unit's statement through its C++ host (`EE_UNITS_CU_*`: cu_body.rs' game host).
fn cu_host(op: i32, obj: u64, a: u64) -> i64 {
    use crate::units::cu_body::CuHost;
    crate::units::cu_body::game::Game::default().cu(op, obj, a, 0, 0, &mut [0.0; 4])
}

/// The unit's `GetModel()->GetNumParts()` (the update host's turret test reads it too: uai_fwd_view.rs).
pub(crate) fn model_parts(obj: u64) -> i32 {
    cu_host(crate::units::cu_life::EE_UNITS_CU_UNIT_MODEL_PARTS, obj, obj) as i32
}

/// The unit's `GetModel()` (an `EEGraphicObject*`: its stats' model, a foundation's player graphic).
fn model_of(obj: u64) -> u64 {
    cu_host(crate::units::cu_body::EE_UNITS_CU_MODEL, obj, 0) as u64
}

/// A tiny complex unit call (`EE_UNITS_CU_T_DO_*`).
fn cu_tiny_call(action: i32, obj: u64, m: Option<&[f32; 16]>, v: [f32; 3]) {
    let ptr = m.map_or(std::ptr::null(), |m| m.as_ptr().cast());
    // SAFETY: the live complex unit; optional 16-float matrix lives for the call
    cu_tiny(action, vp(obj), ptr, 1, 0, v[0], v[1], v[2]);
}

/// Pure class dispatch over the already resolved class. The same category
/// has different body codes for flight and land building tests.
fn class_flag(row: usize, class: &crate::world::UnitClass) -> bool {
    let f = &class.fields;
    let chosen = crate::units::cls_dispatch::EE_UNIT_CLASS_BODIES[row].get(f.mCategory as usize).copied().unwrap_or(0);
    match chosen {
        1 => true,
        2 => row == EE_UNITS_BODY_FLIES_OVER && f.mDomains & 1 != 0,
        3 => row == EE_UNITS_BODY_IS_LAND_BUILDING,
        _ => false,
    }
}

/// `HasSwimAnimation()`: the unit can move on terrain kind 1 and its model has more than one frame of animation 2.
pub fn has_swim_animation(obj: u64) -> bool {
    if !Game.can_move_on_terrain(obj, 1) {
        return false;
    }
    let model = model_of(obj);
    crate::units::rec::with_graphic_fields(model, |g| g.mFrameCounts[2] > 1).unwrap_or(false)
}

/// `kTerrainDeepWater`
const TERRAIN_DEEP_WATER: i64 = 1;

/// `IsSwimming()`: it has a swim animation, stands on deep water and cruises above the ground.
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
    deep && cruise > (crate::host::game().ee_units_pm_host_mesh)(MESH_Z, at[0], at[1])
}

/// The unit's `mGoalState` (0: none).
fn goal_state(obj: u64) -> u64 {
    with_unit(obj, |u| u.goal_handle())
}

/// The class's effects (`GetEffects()` indexes): the death, splash and shell hole effects
const CLASS_EFFECT_DEATH: usize = 1;
const CLASS_EFFECT_SPLASH: usize = 8;
const CLASS_EFFECT_SHELL_HOLE: usize = 26;

/// `f` over the view of the live unit `obj` (the physics model's caller holds the world).
fn with_unit<R: Default>(obj: u64, f: impl FnOnce(&UnitView<'_>) -> R) -> R {
    crate::units::rec::with_read(|t| match crate::units::rec::unit_view(t, obj) {
        Some(u) => f(&u),
        None => R::default(),
    })
}

/// The object as the C++ calls' pointer.
fn vp(obj: u64) -> *mut std::ffi::c_void {
    obj as usize as *mut std::ffi::c_void
}

/// The unit's `mUnitClass` (0: none).
fn class_of(obj: u64) -> u64 {
    crate::units::rec::unit_class_handle(obj)
}

/// A complex unit's body (`ee_units_cu_body`).
fn cu_do(what: i32, obj: u64, a: i64, b: i64, c: i64) {
    crate::units::cu_body::game::run_body(what, obj, (a, b, c));
}

/// `gPhysics->GetRandom()`: the physics stream's draw (its `URandom` member).
pub(crate) fn physics_random() -> f32 {
    crate::units::uc_view::physics_generate()
}

/// `unit->IsPassableBy(obj)` (a unit's virtual).
pub(crate) fn passable_by(unit: u64, obj: u64) -> bool {
    // SAFETY: the caller's contract: live units
    unit_call(EE_UNITS_VC_IS_PASSABLE_BY, vp(unit), obj as i64, 0, 0, 0) != 0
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
pub struct Game;

// SAFETY (every call): the C++ functions take the objects the C++ handed in (live units, tiles, nodes under the
// world lock) and pointers to this side's buffers of the sizes they write.
impl PmHost for Game {
    fn tick(&mut self) -> EeUnitsPmTick {
        let mut out = EeUnitsPmTick::default();
        crate::units::rec::with_read(|t| {
            if let Some(p) = crate::world::view::WorldView::global(t).and_then(|w| w.physics()) {
                let p = p.get();
                out.tick_seconds = p.mTickSeconds;
                out.ticks_per_second = p.mTicksPerGameSecond;
                out.tick_time = p.mTickTime;
                out.game_time = p.mGameTime;
            }
        });
        out.collision_period = (crate::host::game().ee_units_pm_host_collision)(0);
        out.detection_flags = (crate::host::game().ee_units_pm_host_collision)(1);
        out.trample_min = pm_flight::trample_min();
        out.height_epsilon = HEIGHT_EPSILON;
        out
    }
    fn random(&mut self) -> f32 {
        physics_random()
    }
    fn noting(&mut self) -> bool {
        crate::units::notes::noting()
    }
    fn note(&mut self, kind: u32, id: u32, words: &[u32]) {
        crate::units::notes::state(kind, id, words)
    }
    fn view(&mut self, obj: u64) -> EeUnitsPmUnit {
        EeUnitsPmUnit { obj }
    }
    fn with_cx(&mut self, obj: u64, f: &mut dyn FnMut(&crate::units::unit_fields::EeUnitsComplexUnitFields)) {
        crate::units::rec::with_unit(obj, |u| f(&u.complex));
    }
    fn with_cx_mut(&mut self, obj: u64, f: &mut dyn FnMut(&mut crate::units::unit_fields::EeUnitsComplexUnitFields)) {
        crate::units::rec::with_unit_mut(obj, |u| f(&mut u.complex));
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
        crate::units::host_fwd::set_unit_transform(obj, t.m);
    }
    fn set_location_point(&mut self, obj: u64, p: Ge3DPoint) {
        // `SetLocation(GE3DPoint(x, y, z), true)`
        cu_tiny_call(crate::units::u12a_small::EE_UNITS_CU_T_DO_SET_LOCATION, obj, None, [p.x, p.y, p.z]);
    }
    fn set_location_xy(&mut self, obj: u64, x: f32, y: f32) {
        cu_tiny_call(EE_UNITS_CU_T_DO_SET_LOCATION_XY, obj, None, [x, y, 0.0]);
    }
    fn update_tile(&mut self, obj: u64, t: &GeTransformation) {
        crate::units::uu_body::game::update_tile(obj, &t.m);
    }
    fn set_scale(&mut self, obj: u64, s: f32) {
        // `mPhysicalModel.SetScale(s)`
        edit_unit(obj, |u| u.physical_model.scale = s);
    }
    fn angular_velocity(&mut self, obj: u64) -> GeOrientation {
        read_unit(obj, |u| u.complex.mAngularVelocity).unwrap_or_default()
    }
    fn set_angular_velocity(&mut self, obj: u64, o: GeOrientation) {
        edit_unit(obj, |u| u.complex.mAngularVelocity = o);
    }
    fn orientation(&mut self, obj: u64) -> GeOrientation {
        read_unit(obj, |u| u.complex.mOrientation).unwrap_or_default()
    }
    fn set_orientation(&mut self, obj: u64, o: GeOrientation) {
        edit_unit(obj, |u| u.complex.mOrientation = o);
    }
    fn max_velocity(&mut self, obj: u64) -> f32 {
        pm_flight::unit_rate(obj, pm_flight::EE_UNITS_PM_RATE_MAX_VELOCITY)
    }
    fn acceleration(&mut self, obj: u64) -> f32 {
        pm_flight::unit_rate(obj, pm_flight::EE_UNITS_PM_RATE_ACCELERATION)
    }
    fn inverse_acceleration(&mut self, obj: u64) -> f32 {
        pm_flight::unit_rate(obj, pm_flight::EE_UNITS_PM_RATE_INVERSE_ACCELERATION)
    }
    fn angular_acceleration(&mut self, obj: u64) -> f32 {
        pm_flight::unit_rate(obj, pm_flight::EE_UNITS_PM_RATE_ANGULAR_ACCELERATION)
    }
    fn max_angular_velocity(&mut self, obj: u64) -> f32 {
        pm_flight::unit_rate(obj, pm_flight::EE_UNITS_PM_RATE_MAX_ANGULAR_VELOCITY)
    }
    fn inverse_angular_acceleration(&mut self, obj: u64) -> f32 {
        pm_flight::unit_rate(obj, pm_flight::EE_UNITS_PM_RATE_INVERSE_ANGULAR_ACCELERATION)
    }
    fn turn_rates(&mut self, obj: u64) -> [f32; 3] {
        use crate::units::pm_flight::*;
        unit_rates(
            obj,
            [
                EE_UNITS_PM_RATE_ANGULAR_ACCELERATION,
                EE_UNITS_PM_RATE_MAX_ANGULAR_VELOCITY,
                EE_UNITS_PM_RATE_INVERSE_ANGULAR_ACCELERATION,
            ],
        )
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
    fn next_waypoint(&mut self, obj: u64, out: &mut Ge3DPoint) -> i32 {
        match read_unit(obj, |u| u.waypoints.as_deref().and_then(|w| w.front().map(|wp| wp.location))).flatten() {
            Some(loc) => {
                *out = point(loc);
                0
            }
            None => crate::units::waypoints::EE_UNITS_WAYPOINTS_NONE,
        }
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
        let model = model_of(obj);
        crate::units::rec::with_graphic_fields(model, |g| g.mFrameTimes[animation as usize] as u32).unwrap_or(0)
    }
    fn tile_of(&mut self, obj: u64) -> u64 {
        crate::units::rec::unit_tile_handle(obj)
    }
    fn goal_kind(&mut self, obj: u64) -> u8 {
        with_unit(obj, |u| u.goal().map_or(0, |g| g.0))
    }
    fn attack_target(&mut self, obj: u64) -> u64 {
        let cast = goal(ASK_ATTACK_CAST, goal_state(obj));
        if cast == 0 {
            return 0;
        }
        goal(ASK_ATTACK_TARGET, cast)
    }
    fn heal_target(&mut self, obj: u64) -> u64 {
        let cast = goal(ASK_HEAL_CAST, goal_state(obj));
        if cast == 0 {
            return 0;
        }
        goal(ASK_HEAL_TARGET, cast)
    }
    fn is_cast_goal(&mut self, obj: u64) -> bool {
        goal(ASK_CAST_CALAMITY, goal_state(obj)) != 0
    }
    fn goal_location(&mut self, obj: u64) -> Ge3DPoint {
        let g = goal_state(obj);
        if g == 0 {
            return Ge3DPoint::default();
        }
        goal_point(ASK_LOCATION, g)
    }
    fn calamity_target_location(&mut self, obj: u64) -> Ge3DPoint {
        let cast = goal(ASK_CAST_CALAMITY, goal_state(obj));
        if cast == 0 {
            return Ge3DPoint::default();
        }
        goal_point(ASK_CALAMITY_LOCATION, cast)
    }
    fn goal_facing(&mut self, obj: u64, yaw: &mut f32) -> bool {
        // `GetGoal()`: a location goal or a heal goal (yaw 0)
        let g = goal_state(obj);
        if goal(ASK_HAS_LOCATION, g) == 0 {
            return false;
        }
        *yaw = goal_point(ASK_YAW, g).x;
        true
    }
    fn gather_resource(&mut self, obj: u64) -> u64 {
        let g = goal_state(obj);
        if g == 0 || goal_kind_of(g) != GOAL_GATHER {
            return 0;
        }
        goal(ASK_GATHER_RESOURCE, g)
    }
    fn build_target(&mut self, obj: u64) -> u64 {
        let g = goal_state(obj);
        if g == 0 || goal_kind_of(g) != GOAL_BUILD_REPAIR {
            return 0;
        }
        goal(ASK_BUILD_TARGET, g)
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
        with_unit_class(unit, |_, c| class_flag(EE_UNITS_BODY_FLIES_OVER, c)).unwrap_or(false)
    }
    fn has_arrived(&mut self, obj: u64, distance: f32) -> bool {
        crate::units::ucn_noted::ee_units_ucn_has_arrived(class_of(obj), obj, distance)
    }
    fn is_swimming(&mut self, obj: u64) -> bool {
        is_swimming(obj)
    }
    fn place_on_ground(&mut self, obj: u64, p: Ge3DPoint) {
        crate::units::cu_more::game::run_more(
            EE_UNITS_CUM_DO_PLACE_ON_GROUND,
            obj,
            (0, 0, 0),
            &mut [p.x, p.y, p.z, 0.0],
        );
    }
    fn height_at(&mut self, obj: u64, p: Ge3DPoint) -> f32 {
        crate::units::ucn_noted::ee_units_ucn_height_at(class_of(obj), obj, p.x, p.y, p.z)
    }
    fn set_animation(&mut self, obj: u64, a: i32, b: i32, paused: bool) {
        cu_do(EE_UNITS_CU_DO_SET_ANIMATION, obj, a as i64, b as i64, i64::from(paused));
    }
    fn set_blocking_unit(&mut self, obj: u64, blocker: u64) {
        cu_do(EE_UNITS_CU_DO_SET_BLOCKING_UNIT, obj, blocker as i64, 0, 0);
    }
    fn clear_goal_queue(&mut self, obj: u64) {
        cu_do(EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE, obj, 0, 0, 0);
    }
    fn start_action(&mut self, obj: u64, action: i32) {
        cu_do(EE_UNITS_CU_DO_START_ACTION, obj, action as i64, 0, 0);
    }
    fn action_changed(&mut self, obj: u64) {
        let class = class_of(obj);
        // SAFETY: the live unit and its class
        uck_call(EE_UNITS_UCK_DO_ACTION_CHANGED, vp(class), vp(obj), 0, 0, 0, 0.0);
    }
    fn can_stand_on(&mut self, obj: u64, x: i32, y: i32) -> bool {
        crate::units::uu_ffi::ee_units_uu_can_stand_on(x, y, obj) != 0
    }
    fn friendly(&mut self, obj: u64, other: u64) -> bool {
        // `other->mPlayer == obj->mPlayer || obj->mPlayer->mEnemies[other->mPlayer->mPlayerID] == 0`
        crate::world::game_hooks::with_world(|w| {
            let mine = crate::units::rec::unit_in(w, obj).and_then(|u| u.rts.mPlayer);
            let theirs = crate::units::rec::unit_in(w, other).and_then(|u| u.rts.mPlayer);
            if theirs == mine {
                return Some(true);
            }
            let m = mine.and_then(|id| w.player(id))?;
            let o = theirs.and_then(|id| w.player(id))?;
            Some(m.saved.mEnemies[o.raw_id() as usize] == 0)
        })
        .unwrap_or(false)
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
        crate::units::rec::with_map(0, |m| m.tile(x as u32 as i64, y as u32 as i64).map_or(0, |v| v.as_handle()))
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
        (crate::host::game().ee_units_pm_host_is_edge_tile)(x, y) != 0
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
            cls.is_some_and(|c| class_flag(EE_UNITS_BODY_IS_LAND_BUILDING, c))
                && !u.unit.mComplexUnit.and_then(|id| w.units().get(id)).is_some_and(|linked| linked.complex.mIsBuilt)
        })
        .unwrap_or(false)
    }
    fn ground_point(&mut self, p: Ge3DPoint) -> Ge3DPoint {
        point((crate::host::game().ee_units_pm_host_ground_point)(p.x, p.y, p.z))
    }
    fn terrain_pitch(&mut self, t: &GeTransformation) -> f32 {
        let m = flat(t);
        (crate::host::game().ee_units_pm_host_terrain_tilt)(&m, 0)
    }
    fn terrain_roll(&mut self, t: &GeTransformation) -> f32 {
        let m = flat(t);
        (crate::host::game().ee_units_pm_host_terrain_tilt)(&m, 1)
    }
    fn edge_planes(&mut self) -> [Ge3DPlane; 4] {
        // the terrain mesh's left, right, front and back planes (`GE3DPlane`: its point, its normal)
        let plane = |i: i32| (crate::host::game().ee_units_pm_host_edge_plane)(i);
        [plane(0), plane(1), plane(2), plane(3)]
    }
    fn mesh_ground(&mut self, x: f32, y: f32) -> f32 {
        // the descending plane's floor: the mesh's height at the point, 0 off its tiles
        if (crate::host::game().ee_units_pm_host_mesh)(MESH_VALID, x, y) == 0.0 {
            return 0.0;
        }
        (crate::host::game().ee_units_pm_host_mesh)(MESH_Z, x, y)
    }
    fn adjust_dive_depth(&mut self, obj: u64, io: &mut Ge3DPoint) {
        let p = [io.x, io.y, io.z];
        io.z = crate::units::uu_ffi::seabed(1, obj, p);
    }
    fn splash(&mut self, obj: u64, p: Ge3DPoint) {
        effect(EFFECT_SPLASH, obj, p)
    }
    fn death_effect(&mut self, obj: u64) {
        effect(EFFECT_DEATH, obj, Ge3DPoint::default())
    }
    fn impact_decal(&mut self, obj: u64, p: Ge3DPoint) {
        effect(EFFECT_DECAL, obj, p)
    }
    fn land_ripple(&mut self, p: Ge3DPoint) {
        effect(EFFECT_RIPPLE, 0, p)
    }
    fn carrier_tag_count(&mut self, carrier: u64) -> i32 {
        // the carrier's tag points of its animation (pm_air.rs's deck walk): their count, -1 without a list
        let tags = carrier_op(CARRIER_TAGS, carrier, 0, None, None);
        if tags == 0 {
            return -1;
        }
        carrier_op(CARRIER_TAG_COUNT, tags, 0, None, None) as i32
    }
    fn carrier_tag(&mut self, carrier: u64, index: i32) -> Ge3DPoint {
        // point `index` at the carrier's frame in its location scaled by its stats (IsDocked's and FollowCarrier's
        // EETagPointList::Scale and GetPoint)
        let mut p = [0.0f32; 3];
        let tags = carrier_op(CARRIER_TAGS, carrier, 0, None, None);
        if tags == 0 {
            return point(p);
        }
        let mut m = flat(&PmHost::location(self, carrier));
        carrier_op(CARRIER_SCALE, carrier, 0, Some(&mut m), None);
        let mut q = [0.0f32; 3];
        carrier_op(CARRIER_POINT, carrier, index, Some(&mut m), Some(&mut q));
        p = q;
        point(p)
    }
    fn route_dock_waypoint(&mut self, obj: u64) {
        let class = crate::world::game_hooks::with_world_mut(|w| {
            w.unit_diagnostics.physics.deck_walk();
            crate::units::rec::unit_in(w, obj)
                .and_then(|u| u.unit.mUnitClass)
                .and_then(|id| w.class(id))
                .map_or(0, |class| class.as_handle())
        });
        crate::units::ucn_noted::ee_units_ucn_route_dock_waypoint(class, obj)
    }
    fn home_base(&mut self, obj: u64) -> u64 {
        with_world_unit(obj, |w, u| w.units().handle_of_opt(u.complex.mHomeBase)).unwrap_or(0)
    }
    fn gate_links(&mut self, obj: u64, carrier: &mut u64, last: &mut u64) -> bool {
        // a gate's first part (no previous part, a next one): its last linked carrier and last linked part
        let Some((previous, tail)) = with_world_unit(obj, |w, u| {
            if w.units().handle_of_opt(u.complex.mPreviousPart) != 0
                || w.units().handle_of_opt(u.complex.mNextPart) == 0
            {
                return None;
            }
            let last = crate::units::host_fwd::linked_tail_in(w, u);
            Some((w.units().handle_of_opt(last.complex.mPreviousPart), last.as_handle()))
        })
        .flatten() else {
            return false;
        };
        *carrier = previous;
        *last = tail;
        true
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

fn edit_unit(obj: u64, f: impl FnOnce(&mut crate::world::unit::Unit)) {
    crate::units::rec::with_unit_mut(obj, f);
}

/// The projectile's and the missile's reads and writes (pm_flight.rs).
impl FlightHost for Game {
    fn location(&mut self, obj: u64) -> [f32; 16] {
        flat(&PmHost::location(self, obj))
    }
    fn set_contact_location(&mut self, obj: u64, p: [f32; 3]) {
        edit_unit(obj, |u| u.complex.mInitialContactLocation = point(p));
    }
    fn flight_time(&mut self, obj: u64) -> i32 {
        read_unit(obj, |u| u.complex.mFlightTime).unwrap_or(0)
    }
    fn class_gravity(&mut self, obj: u64) -> f32 {
        with_unit_class(obj, |_, c| c.fields.mAcceleration).unwrap_or(0.)
    }
    fn orientation(&mut self, obj: u64) -> [f32; 3] {
        read_unit(obj, |u| {
            let o = u.complex.mOrientation;
            [o.yaw, o.pitch, o.roll]
        })
        .unwrap_or([0.0; 3])
    }
    fn is_meteor(&mut self, obj: u64) -> bool {
        with_unit_class(obj, |_, c| u64::from(c.fields.mUnitType) == UNIT_TYPE_METEOR).unwrap_or(false)
    }
    fn max_velocity(&mut self, obj: u64) -> f32 {
        pm_flight::unit_rate(obj, pm_flight::EE_UNITS_PM_RATE_MAX_VELOCITY)
    }
    fn launch_speed(&mut self, obj: u64, launcher: bool) -> f32 {
        // `mPlayer->mUnitClassUpgrades[(launcher ? mLauncherClass : mUnitClass)->mUnitType]->mLaunchSpeed`
        with_world_unit(obj, |w, u| {
            let cid = if launcher { u.complex.mLauncherClass } else { u.unit.mUnitClass }?;
            let ty = w.class(cid)?.fields.mUnitType as usize;
            let owner = crate::units::rec::player_handle_in(w, u.rts.mPlayer);
            let upgrade = *w.player_by_handle(owner)?.objects.upgrades.get(ty)?;
            Some(w.upgrade(upgrade)?.fields.mLaunchSpeed)
        })
        .flatten()
        .unwrap_or(0.)
    }
    fn projectile_start(&mut self, obj: u64) -> [f32; 3] {
        read_unit(obj, |u| {
            let p = u.complex.mProjectileStart;
            [p.x, p.y, p.z]
        })
        .unwrap_or([0.0; 3])
    }
    fn tick_seconds(&mut self) -> f32 {
        PmHost::tick(self).tick_seconds
    }
    fn ground_z(&mut self, p: [f32; 3]) -> f32 {
        self.ground_point(point(p)).z
    }
    fn velocity(&mut self, obj: u64) -> f32 {
        read_unit(obj, |u| u.complex.mVelocity).unwrap_or(0.0)
    }
    fn stats(&mut self, obj: u64) -> [f32; 3] {
        let s = PmHost::stats(self, obj);
        [s.max_velocity, s.acceleration, s.max_angular_velocity]
    }
    fn drop_target(&mut self, obj: u64) -> [f32; 3] {
        let mut p = [0.0f32; 3];
        // `EECombatFindDropLocation(unit, NULL, p)`
        // SAFETY: the live unit; this side's point
        // SAFETY: live unit on the simulation thread
        crate::combat::cg_query::ee_units_cgq_find_drop_location(obj, 0, &mut p);
        p
    }
    fn set_velocity(&mut self, obj: u64, v: f32) {
        crate::world::game_hooks::with_world_mut(|w| {
            let Some(id) = w.units().id_of_handle(obj) else { return };
            let bc = w.units().get(id).and_then(|u| w.upgrade(u.unit.mStats?.raw_u64())).map_or(0., |s| s.fields.mBC);
            if let Some(u) = w.units_mut().get_mut(id) {
                crate::units::cu_inline::set_velocity(&mut u.complex, bc, v);
            }
        });
    }
    fn update_tile(&mut self, obj: u64, m: &[f32; 16]) {
        let matrix = std::array::from_fn(|r| std::array::from_fn(|c| m[4 * r + c]));
        crate::units::uu_body::game::update_tile(obj, &matrix);
    }
    fn capture(&mut self, tag: u32, input: &[u8], output: &[u8]) {
        if !capture_record::active() {
            return;
        }
        let mut r = capture_record::Record::new(tag);
        r.bytes(input);
        r.bytes(output);
        r.commit();
    }
}

/// `kUnitTypeMeteor` (ee/EEUnitClassIDs.h)
const UNIT_TYPE_METEOR: u64 = 0x325;

/// `kHeightEpsilon` (ee/EEGlobalConstants.h)
const HEIGHT_EPSILON: f32 = 0.01;

/// TEST ONLY: the PMST note of a step of model `kind` (pm_note.rs): the unit's state after it, read in place.
pub fn note_step(kind: i32, obj: u64, action: u32) {
    let ticks = crate::units::rec::with_read(|t| {
        crate::world::view::WorldView::global(t).and_then(|w| w.physics()).map_or(0, |p| p.get().mNumTicksDone)
    });
    let out = crate::world::game_hooks::with_world_mut(|w| {
        let u = crate::units::rec::unit_in(w, obj)?;
        let m = flat(&u.physical_model.location);
        let a = u.complex.mAngularVelocity;
        let p = u.complex.mInitialContactLocation;
        let o = u.complex.mOrientation;
        let blocker = u.complex.mBlockingUnit.and_then(|id| w.units().get(id)).map_or(0xffff_fffe, |b| b.rts.mUnitID);
        let (rts, fields, c) = (&u.rts, &u.unit, &u.complex);
        let floats = [
            c.mVelocity,
            a.yaw,
            a.pitch,
            a.roll,
            c.mPushVelocityX,
            c.mPushVelocityY,
            c.mRoll,
            c.mF220,
            c.mCollisionResolutionCount,
            p.x,
            p.y,
            p.z,
            o.yaw,
            o.pitch,
            o.roll,
            c.mHeight,
        ];
        let mut words: Vec<u32> = m.iter().map(|f| f.to_bits()).collect();
        words.extend(floats.iter().map(|f| f.to_bits()));
        words.extend([
            u32::from(c.mCollisionState),
            blocker,
            c.mCurrentPhysicsAction,
            rts.mTileX as u32,
            rts.mTileY as u32,
            u32::from(c.mHasArrived),
            c.mAnimation as u32,
            u32::from(c.mIsAnimationPaused),
            c.mAnimationTime,
            fields.mHitPoints as u32,
            c.mPushImmuneUntil,
        ]);
        let id = rts.mUnitID;
        Some(w.unit_diagnostics.physics.note(ticks, kind as u32, id, action, &words))
    });
    if let Some(out) = out {
        pm_note::publish(out);
    }
}
