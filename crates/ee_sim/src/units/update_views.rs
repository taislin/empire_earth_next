//! The update and `ActionChanged` hosts' plain reads over the world views (the units' round 1, branch rust-units1):
//! every `EE_UNITS_UPD_R_*` / `EE_UNITS_ACT_R_*` read that is one member of the unit, its class, its stats, the
//! world or the physics is answered here, in place, at the moment the sequence asks; the C++ host
//! (EEUnitUpdate.cpp `EEUpdateRead`) keeps only the reads that call a method or reach an object the views do not
//! cover. [`ViewUpdateHost`] wraps the C++ table for both entry points (update.rs, actions.rs).

use crate::units::actions::*;
use crate::units::rec::{unit_view, with_unit_mut, with_units_mut};
use crate::units::update::*;
use crate::world::view::{UnitView, WorldRead, WorldView};

/// `kAIKindAircraftCarrier`
const AI_KIND_AIRCRAFT_CARRIER: u64 = 0xf;
/// `kUnitAINoHeading`: no initial contact heading
const NO_HEADING: f32 = -10000.0;

fn b(v: bool) -> i64 {
    i64::from(v)
}

fn bits(v: f32) -> i64 {
    i64::from(v.to_bits())
}

fn class_view<'t>(t: &'t WorldRead, class_handle: u64) -> Option<crate::world::view::ClassView<'t>> {
    crate::units::rec::class_view(t, class_handle)
}

fn with_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    crate::units::rec::with_read(f)
}

/// The plain read `code` of the complex unit `unit` (an `EEComplexUnit*`) whose class `class` (the host's
/// `EEUnitClass*`, the one the C++ host read as `theClass`) runs the sequence; None for a read the C++ host answers
/// (or one whose object the unit lacks: the C++ expression's own outcome).
pub fn view_read(t: &WorldRead, unit: u64, class_handle: u64, code: i32) -> Option<i64> {
    // These reads belong to the fallback host. Do not fetch a unit or class just to delegate.
    if matches!(
        code,
        EE_UNITS_UPD_R_PHYSICS_MODEL
            | EE_UNITS_UPD_R_CALAMITY_CAMOUFLAGE
            | EE_UNITS_UPD_R_IS_PRIEST
            | EE_UNITS_UPD_R_WORK_TIME_FACTOR
            | EE_UNITS_UPD_R_MINE
            | EE_UNITS_UPD_R_MINE_RESOURCE_TYPE
            | EE_UNITS_ACT_R_RANDOM
            | EE_UNITS_ACT_R_QUEUED_GOALS
            | EE_UNITS_ACT_R_DEATH_EFFECT
            | EE_UNITS_ACT_R_DEATH_SOUND
            | EE_UNITS_ACT_R_BLOOD_STAIN
            | EE_UNITS_ACT_R_HOME_BASE
            | EE_UNITS_ACT_R_BOMBER
    ) {
        return None;
    }
    // Resolve the unit's own class with it. The host class can differ.
    // Only fetch a goal for the read that needs it, in the same world.
    enum Read {
        Kind(i64),
        PathAttempts(i32, crate::units::goal_obj::GoalCall),
    }
    let (u, class, goal_read) = crate::units::rec::with_unit_view(t, unit, |w, u| {
        if !u.is_complex() {
            return None;
        }
        let class = u.class_in(w)?;
        let read = match code {
            EE_UNITS_UPD_R_GOAL_KIND => Some(Read::Kind(u.goal_in(w).map_or(-1, |g| i64::from(g.0)))),
            EE_UNITS_ACT_R_PATH_ATTEMPTS_EXCEEDED => {
                let goal = u.goal_handle();
                let record = w.goals().get_raw(goal);
                let call = crate::units::goal_obj::GoalCall::from_record(
                    goal,
                    crate::units::rust_goal::EE_UNITS_GOAL_MAX_PATH_ATTEMPTS,
                    record,
                );
                Some(Read::PathAttempts(record.map_or(0, |g| g.path_attempts), call))
            }
            _ => None,
        };
        Some((u, class, read))
    })??;
    match goal_read {
        Some(Read::Kind(kind)) => return Some(kind),
        Some(Read::PathAttempts(attempts, call)) => {
            let max = call.invoke((0, 0));
            return Some(b(attempts as u32 > max as i32 as u32));
        }
        None => {}
    }
    let host_class = class_view(t, class_handle);
    let hf = || host_class.map(|h| &h.unit_class().fields);
    let cf = &class.unit_class().fields;
    let c = u.complex_fields();
    let stats = || u.stats().map(|s| &s.upgrade().fields);
    let world = || WorldView::global(t);
    Some(match code {
        EE_UNITS_UPD_R_MEDIC => b(hf()?.mIsMedic),
        // units round 22 (was the C++ host's): `EEHerd::IsAnimalOnMap(theUnit)` (cp herd_world.rs)
        #[cfg(not(test))]
        EE_UNITS_UPD_R_ANIMAL_ON_MAP => b(crate::cp::herd_world::game::ee_cp_is_animal_on_map(unit)),
        // theUnit->GetPosition(): the complex unit's location's z
        EE_UNITS_UPD_R_POSITION_Z => bits(crate::units::unit_geom::position(&u)[2]),
        EE_UNITS_UPD_R_REGENERATES => match stats() {
            Some(s) => b(s.mRegeneration > 0),
            None => 0,
        },
        EE_UNITS_UPD_R_HERD => b(u.herd_handle() != 0),
        EE_UNITS_UPD_R_OWNER => i64::from(u.player()?.id()),
        EE_UNITS_UPD_R_TILE_X => u.tile_xy().0,
        EE_UNITS_UPD_R_COMMAND => i64::from(u.command_type()),
        EE_UNITS_UPD_R_UNIT_TYPE => class.unit_type() as i64,
        EE_UNITS_UPD_R_HIT_POINTS => u.hit_points(),
        EE_UNITS_UPD_R_FAMILY => class.family() as i64,
        EE_UNITS_UPD_R_BUILT => b(u.is_built()),
        EE_UNITS_UPD_R_FLIGHT_TIME => c.mFlightTime as i64,
        EE_UNITS_UPD_R_CONVERSION_START => c.mConversionStartTime as i64,
        EE_UNITS_UPD_R_CINEMATIC => b(world()?.in_cinematic()),
        EE_UNITS_UPD_R_TICK_MS => world()?.tick_ms(),
        EE_UNITS_UPD_R_PHYSICS_ORDER => c.mCurrentPhysicsOrder as i64,
        EE_UNITS_UPD_R_PHYSICS_ACTION => c.mCurrentPhysicsAction as i64,
        EE_UNITS_UPD_R_CLASS_UNARMED => b(hf()?.mAttack == 0),
        EE_UNITS_UPD_R_STATS_POWER => stats()?.mPower as i64,
        EE_UNITS_UPD_R_GAME_TIME => world()?.game_time(),
        EE_UNITS_UPD_R_GRAZE_TIME => c.mGrazeTime as i64,
        EE_UNITS_UPD_R_GATHER_TIME_2 => stats()?.mGatherTimes[2] as i64,
        EE_UNITS_UPD_R_GATHER_TIME_6 => stats()?.mGatherTimes[6] as i64,
        EE_UNITS_UPD_R_WORK_TIMER => c.mWorkTimer as i64,
        EE_UNITS_UPD_R_FIRST_PART => b(u.previous_part_handle() == 0),
        EE_UNITS_UPD_R_HAS_NEXT_PART => b(u.next_part_handle() != 0),
        EE_UNITS_UPD_R_OPEN_FRACTION => bits(c.mOpenFraction),
        EE_UNITS_ACT_R_ANIMATION => c.mAnimation as i64,
        EE_UNITS_ACT_R_LAND_BUILDING => b(host_class?.land_building()),
        EE_UNITS_ACT_R_CLASS_ARMED => b(hf()?.mAttack > 0),
        EE_UNITS_ACT_R_FIRE_OVER_WALLS => b(stats()?.mCanFireOverWalls),
        EE_UNITS_ACT_R_IS_WALL => b(class.wall()),
        EE_UNITS_ACT_R_ROTTING_TIME => hf()?.mRottingTime as i64,
        EE_UNITS_ACT_R_CLASS_RESOURCE_AMOUNT => cf.mResourceAmount as i64,
        EE_UNITS_ACT_R_NO_HEADING => b(c.mInitialContactHeading == NO_HEADING),
        EE_UNITS_ACT_R_DOMAINS => i64::from(cf.mDomains),
        EE_UNITS_ACT_R_CATEGORY => class.category() as i64,
        EE_UNITS_ACT_R_CONTAINER => b(u.container_handle() != 0),
        EE_UNITS_ACT_R_RESOURCE_AMOUNT => u.resource_amount(),
        EE_UNITS_ACT_R_AIRCRAFT_CARRIER => b(class.ai_kind() == AI_KIND_AIRCRAFT_CARRIER),
        EE_UNITS_ACT_R_EXITING_UNIT => c.mExitingUnitID as i64,
        EE_UNITS_ACT_R_AIR_TRAFFIC_TYPE => cf.mAirTrafficType as i64,
        EE_UNITS_ACT_R_CLEARANCE_GRANTED => b(c.mIsClearanceGranted),
        EE_UNITS_ACT_R_COMMANDABLE => b(u.commandable()),
        // units round 20 (fork C): were the C++ host's
        EE_UNITS_ACT_R_WORLD_CLEARING => b(world()?.clearing()),
        EE_UNITS_ACT_R_IS_HUMAN => b(crate::units::player_kind::kind_of(u.player()?.handle())
            == crate::units::player_kind::EeUnitsPlayerKindTag::Human),
        EE_UNITS_ACT_R_BUILD_QUEUE_EMPTY => b(c.mCitizenBuildQueue.is_empty()),
        // EEGetAttackFrameSet (cu_wheel.rs), as an unsigned long
        EE_UNITS_ACT_R_ATTACK_FRAME_SET => i64::from(crate::units::cu_wheel::attack_frame_set(
            c.mIsSpecialAttack,
            class.unit_type() as u32,
            stats()?.mCanFireOverWalls,
            c.mIsFiringHigh,
        ) as u32),
        _ => return None,
    })
}

/// The C++ update host with its plain reads answered by [`view_read`] (`unit`: the host's unit; the class is the
/// table's).
pub struct ViewUpdateHost<'h> {
    pub host: &'h EeUnitsUpdateHost<'h>,
    pub unit: u64,
}

impl UpdateHost for ViewUpdateHost<'_> {
    fn read(&mut self, code: i32) -> i64 {
        #[cfg(not(test))]
        if code == crate::units::actions::EE_UNITS_ACT_R_SWIMMING {
            // `IsSwimming()` (pm_host.rs)
            return i64::from(crate::units::pm_host::is_swimming(self.unit));
        }
        #[cfg(not(test))]
        if code == EE_UNITS_ACT_R_WAYPOINTS {
            return crate::units::waypoints::with_list(self.unit, |l| l.len()).unwrap_or(0) as i64;
        }
        if let Some(v) = with_read(|t| view_read(t, self.unit, self.host.class, code)) {
            return v;
        }
        #[cfg(not(test))]
        if let Some(v) = crate::units::cu_view::upd_read_view((self.unit, self.host.class), code) {
            return v;
        }
        let c = self.host.ctx.get();
        (self.host.read)(&c, code)
    }
    #[cfg(not(test))]
    fn combat_timers(&mut self) {
        // USST records the host operations independently of the USTM leaf digest.
        // Preserve both even when the live timer needs no write.
        crate::units::notes::update(EE_UNITS_UPD_RELOAD_TIMER, 0, 0);
        crate::units::notes::update(EE_UNITS_UPD_TARGET_SEARCH_TIMER, 0, 0);
        crate::units::ucp_people::game::combat_timers(self.unit);
    }

    fn act(&mut self, code: i32, a: i64, b: i64) -> i64 {
        #[cfg(not(test))]
        if code == crate::units::update::EE_UNITS_UPD_PHYSICS_STEP {
            // `EEUpdateClass(ctx)->mPhysicsModel->Step(unit)` (pm.rs), noted first as the C++ act host noted it
            crate::units::notes::host_op(code, EE_UNITS_ACT_RELEASE_HEAL_EFFECT, a, b);
            crate::units::pm::step_of_class(self.host.class, self.unit);
            return 0;
        }
        #[cfg(not(test))]
        match code {
            // the unit's path (the paths lane's round 1: waypoints.rs), noted first as the C++ act host noted them
            EE_UNITS_ACT_CANCEL_PATHS | EE_UNITS_ACT_FLY_CHECK_PATH | EE_UNITS_ACT_UNIT_NEXT_WAYPOINT => {
                crate::units::notes::host_op(code, EE_UNITS_ACT_RELEASE_HEAL_EFFECT, a, b);
                path_act(self.unit, code);
                return 0;
            }
            // the unit's herd's AttackBack(unit, true) / HandleUnitHit(unit) (ee_cp herd_game.rs; player/tech round 11)
            EE_UNITS_ACT_HERD_ATTACK_BACK | EE_UNITS_ACT_HERD_UNIT_HIT => {
                crate::units::notes::host_op(code, EE_UNITS_ACT_RELEASE_HEAL_EFFECT, a, b);
                // SAFETY: the update's live complex unit, in a herd (actions.rs `base`)
                crate::cp::herd_game::unit_herd_act(self.unit, code == EE_UNITS_ACT_HERD_ATTACK_BACK);
                return 0;
            }
            _ => {}
        }
        if with_read(|t| view_act(t, self.unit, self.host.class, code, a, b)) {
            return 0;
        }
        // the C++ host's note of every operation (TEST ONLY: USST kinds 12, 13), then its compound cases split into
        // their statements (upd_split.rs), which are not noted
        crate::units::notes::host_op(code, EE_UNITS_ACT_RELEASE_HEAL_EFFECT, a, b);
        if let Some(r) = crate::units::upd_split::split(&mut RawUpdateHost(self.host), code, a) {
            return r;
        }
        crate::units::upd_split::UpdSplitHost::act(&mut RawUpdateHost(self.host), code, a, b)
    }
}

/// The C++ update host's operations as they are (upd_split.rs's statements).
struct RawUpdateHost<'h>(&'h EeUnitsUpdateHost<'h>);

impl crate::units::upd_split::UpdSplitHost for RawUpdateHost<'_> {
    fn act(&mut self, code: i32, a: i64, b: i64) -> i64 {
        let mut c = self.0.ctx.get();
        // the record reads and stores and the one-call members first (cu_view.rs)
        #[cfg(not(test))]
        if let Some(v) = crate::units::cu_view::upd_act_view(&mut c, code, a, b) {
            self.0.ctx.set(c);
            return v;
        }
        let r = (self.0.act)(&mut c, code, a, b);
        self.0.ctx.set(c);
        r
    }

    #[cfg(not(test))]
    fn location_matrix(&mut self) -> [f32; 16] {
        let unit = self.0.ctx.get().mUnit as u64;
        let m = crate::units::rec::with_unit(unit, |u| u.physical_model.location.m).unwrap_or_default();
        [
            m[0][0], m[0][1], m[0][2], m[0][3], m[1][0], m[1][1], m[1][2], m[1][3], m[2][0], m[2][1], m[2][2], m[2][3],
            m[3][0], m[3][1], m[3][2], m[3][3],
        ]
    }

    #[cfg(not(test))]
    fn location(&mut self) -> [f32; 3] {
        let unit = self.0.ctx.get().mUnit as u64;
        crate::units::rec::with_unit(unit, |u| {
            let m = &u.physical_model.location.m;
            [m[0][3], m[1][3], m[2][3]]
        })
        .unwrap_or([0.0; 3])
    }

    #[cfg(not(test))]
    fn set_contact_location(&mut self, point: [f32; 3]) {
        let unit = self.0.ctx.get().mUnit as u64;
        crate::units::rec::with_unit_mut(unit, |x| {
            let cur = &mut x.complex.mInitialContactLocation;
            if !(cur.x == point[0] && cur.y == point[1] && cur.z == point[2]) {
                (cur.x, cur.y, cur.z) = (point[0], point[1], point[2]);
            }
        });
    }

    #[cfg(not(test))]
    fn contact_location(&mut self) -> [f32; 3] {
        let unit = self.0.ctx.get().mUnit as u64;
        let cur = crate::units::rec::with_unit(unit, |x| x.complex.mInitialContactLocation).unwrap_or_default();
        [cur.x, cur.y, cur.z]
    }

    #[cfg(not(test))]
    fn store_contact_location(&mut self, point: [f32; 3]) {
        let unit = self.0.ctx.get().mUnit as u64;
        crate::units::rec::with_unit_mut(unit, |x| {
            x.complex.mInitialContactLocation =
                ee_base::math::types::Ge3DPoint { x: point[0], y: point[1], z: point[2] };
        });
    }
}

/// The update host's path statements (waypoints.rs): `CancelPaths(unit, true)`, the landing aircraft's path check,
/// `NextWaypoint()`.
#[cfg(not(test))]
fn path_act(unit: u64, code: i32) {
    use crate::units::waypoints;
    // SAFETY: the update's live complex unit
    match code {
        EE_UNITS_ACT_CANCEL_PATHS => waypoints::cancel_paths(unit),
        EE_UNITS_ACT_FLY_CHECK_PATH => waypoints::fly_check_path(unit),
        _ => {
            waypoints::next_safe(unit);
        }
    }
}

fn halt_unit(unit: &mut crate::world::unit::Unit, bc: f32, action: Option<u32>) {
    let cx = &mut unit.complex;
    if let Some(a) = action {
        cx.mCurrentPhysicsAction = a;
    }
    // (the setter's "when it differs" test keeps a -0.0)
    if cx.mVelocity != 0.0 {
        cx.mVelocity = 0.0;
    }
    cx.mF21C = if 0.0 > bc { 0.0 } else { bc };
    cx.mAngularVelocity = ee_base::math::types::GeOrientation { yaw: 0.0, pitch: 0.0, roll: 0.0 };
}

/// [`halt`] operating directly on `w`.
pub fn halt_in(w: &mut crate::World, u: &UnitView<'_>, action: Option<u32>) {
    let bc = u.stats().map_or(0.0, |s| s.upgrade().fields.mBC);
    let Some(id) = u.unit_id() else { return };
    if let Some(unit) = w.units_mut().get_mut(id) {
        halt_unit(unit, bc, action);
    }
}

/// `mAngularVelocity = GEOrientation(0, 0, 0)` and `SetVelocity(0.0f)` (its `mF21C` the stats' `mBC` when that is
/// not below 0: `max(0.0f, mBC)`), after `SetCurrentPhysicsAction(action)` when one is given: the unit stopped (the
/// update host's `STOP`, the goal host's `HALT`).
pub fn halt(u: &UnitView<'_>, action: Option<u32>) {
    let bc = u.stats().map_or(0.0, |s| s.upgrade().fields.mBC);
    let Some(id) = u.unit_id() else { return };
    with_units_mut(|units| {
        if let Some(unit) = units.get_mut(id) {
            halt_unit(unit, bc, action);
        }
    });
}

/// Stores that need only the target unit. No host calls or linked records
/// are needed between validating the handle, writing the note and applying the edit.
enum UnitStore {
    LastHitPoints,
    ConversionStart(u32),
    FlightTime(i32),
    PhysicsOrder(u32),
    GrazeTime(u32),
    WorkTimer(i32),
    PhysicsAction(u32),
    SearchTimer(i32),
    NextTrigger(u32),
    Pause,
    ClearHeading,
    Rotting(i32),
    ClearArrived,
    ResourceAmount(i32),
    ProductionTime(i32),
    ClearShiftQueued,
    ExitingUnit(i32),
    ClearF220,
    Commandable(bool),
}

impl UnitStore {
    fn decode(code: i32, value: i64) -> Option<Self> {
        Some(match code {
            EE_UNITS_UPD_LAST_HIT_POINTS => Self::LastHitPoints,
            EE_UNITS_UPD_CLEAR_CONVERSION_START => Self::ConversionStart(0),
            EE_UNITS_UPD_SET_FLIGHT_TIME => Self::FlightTime(value as i32),
            EE_UNITS_UPD_SET_PHYSICS_ORDER | EE_UNITS_ACT_SET_PHYSICS_ORDER => Self::PhysicsOrder(value as u32),
            EE_UNITS_UPD_SET_GRAZE_TIME => Self::GrazeTime(value as u32),
            EE_UNITS_UPD_SET_WORK_TIMER | EE_UNITS_ACT_SET_WORK_TIMER => Self::WorkTimer(value as i32),
            EE_UNITS_ACT_SET_PHYSICS_ACTION => Self::PhysicsAction(value as u32),
            EE_UNITS_ACT_SET_TARGET_SEARCH_TIMER => Self::SearchTimer(value as i32),
            EE_UNITS_ACT_SET_NEXT_TRIGGER_TIME => Self::NextTrigger(value as i32 as u32),
            EE_UNITS_ACT_PAUSE_ANIMATION => Self::Pause,
            EE_UNITS_ACT_CLEAR_HEADING => Self::ClearHeading,
            EE_UNITS_ACT_SET_ROTTING => Self::Rotting(value as i32),
            EE_UNITS_ACT_CLEAR_ARRIVED => Self::ClearArrived,
            EE_UNITS_ACT_SET_RESOURCE_AMOUNT => Self::ResourceAmount(value as i32),
            EE_UNITS_ACT_SET_PRODUCTION_TIME => Self::ProductionTime(value as i32),
            EE_UNITS_ACT_CLEAR_SHIFT_QUEUED => Self::ClearShiftQueued,
            EE_UNITS_ACT_SET_EXITING_UNIT => Self::ExitingUnit(value as i32),
            EE_UNITS_ACT_CLEAR_F220 => Self::ClearF220,
            EE_UNITS_ACT_SET_COMMANDABLE => Self::Commandable(value != 0),
            EE_UNITS_ACT_MAKE_COMMANDABLE => Self::Commandable(true),
            _ => return None,
        })
    }

    fn apply_in(self, world: &mut crate::World, unit: u64, note: Option<(i32, i64, i64)>) -> bool {
        let Some(id) = world.units().id_of_handle(unit) else { return false };
        if world.units().get(id).is_none_or(|u| u.rts.mObjectKind.mValue != crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)
        {
            return false;
        }
        if let Some((code, a, b)) = note {
            let notes = &mut world.unit_diagnostics.notes;
            if code >= EE_UNITS_ACT_RELEASE_HEAL_EFFECT {
                notes.action(code, a, b);
            } else {
                notes.update(code, a, b);
            }
        }
        let entry = world.units_mut().get_mut(id).expect("validated unit, no intervening callbacks");
        let c = &mut entry.complex;
        match self {
            Self::LastHitPoints => c.mLastHitPoints = entry.unit.mHitPoints,
            Self::ConversionStart(v) => c.mConversionStartTime = v,
            Self::FlightTime(v) => c.mFlightTime = v,
            Self::PhysicsOrder(v) => c.mCurrentPhysicsOrder = v,
            Self::GrazeTime(v) => c.mGrazeTime = v,
            Self::WorkTimer(v) => c.mWorkTimer = v,
            Self::PhysicsAction(v) => c.mCurrentPhysicsAction = v,
            Self::SearchTimer(v) => c.mTargetSearchTimer = v,
            Self::NextTrigger(v) => c.mNextTriggerTime = v,
            Self::Pause => c.mIsAnimationPaused = true,
            Self::ClearHeading => c.mInitialContactHeading = NO_HEADING,
            Self::Rotting(v) => c.mRottingAwayTime = v,
            Self::ClearArrived => c.mHasArrived = false,
            Self::ResourceAmount(v) => entry.unit.mResourceAmount = v,
            Self::ProductionTime(v) => c.mProductionTime = v,
            Self::ClearShiftQueued => c.mHasShiftQueuedBuild = false,
            Self::ExitingUnit(v) => c.mExitingUnitID = v,
            Self::ClearF220 => {
                if c.mF220 != 0.0 {
                    c.mF220 = 0.0;
                }
            }
            Self::Commandable(v) => c.mIsCommandable = v,
        }
        true
    }
}

/// The operations of the update and `ActionChanged` hosts that are a store of the unit's records or one effect (the
/// units' behaviour lane, round 2; they were EEUnitUpdate.cpp `EEUpdateAct`'s cases): done here with the host's note
/// (USST kinds 12 and 13, noted first as the C++ host did); false for an operation the C++ host does. Each store is
/// the inline setter's member store (an integer setter's "when it differs" test changes nothing observable; a
/// float's keeps a -0.0, so it is kept).
pub fn view_act(t: &WorldRead, unit: u64, class_handle: u64, code: i32, a: i64, b: i64) -> bool {
    if let Some(edit) = UnitStore::decode(code, a) {
        let note = crate::units::notes::noting().then_some((code, a, b));
        return crate::world::game_hooks::with_world_mut(|world| edit.apply_in(world, unit, note));
    }
    if !matches!(
        code,
        EE_UNITS_UPD_SET_PARTS_ROTTING
            | EE_UNITS_ACT_RESET_HEAL_SEARCH
            | EE_UNITS_ACT_DEATH_EFFECT
            | EE_UNITS_ACT_SET_CONVERSION_START
            | EE_UNITS_ACT_SET_FLIGHT_TIME_STATS
            | EE_UNITS_ACT_SET_AMMUNITION
            | EE_UNITS_ACT_STOP
    ) {
        return false;
    }
    let Some(u) = unit_view(t, unit) else { return false };
    if !u.is_complex() {
        return false;
    }
    let class = class_view(t, class_handle);
    // what the stores read, before any store
    let game_time =
        if code == EE_UNITS_ACT_SET_CONVERSION_START { WorldView::global(t).map_or(0, |w| w.game_time()) } else { 0 };
    let stats_flight = u.stats().map(|s| s.upgrade().fields.mFlightTime);
    let heal_delay = class.map(|c| c.unit_class().fields.mHealDelay);
    let ammunition = class.map(|c| c.unit_class().fields.mAmmunition);
    if (code == EE_UNITS_ACT_SET_FLIGHT_TIME_STATS && stats_flight.is_none())
        || (code == EE_UNITS_ACT_RESET_HEAL_SEARCH && heal_delay.is_none())
        || (code == EE_UNITS_ACT_SET_AMMUNITION && ammunition.is_none())
        || (code == EE_UNITS_ACT_DEATH_EFFECT && class.is_none())
    {
        return false;
    }
    let mut parts = Vec::new();
    if code == EE_UNITS_UPD_SET_PARTS_ROTTING {
        let mut next = u.next_part_handle();
        while let Some(part) = unit_view(t, next) {
            if let Some(id) = part.unit_id() {
                parts.push(id);
            }
            next = part.next_part_handle();
        }
    }
    let death_effect = if code == EE_UNITS_ACT_DEATH_EFFECT { class.map_or(0, |c| c.effect_handle(1)) } else { 0 };
    crate::units::notes::host_op(code, EE_UNITS_ACT_RELEASE_HEAL_EFFECT, a, b);
    match code {
        EE_UNITS_UPD_SET_PARTS_ROTTING => {
            with_units_mut(|units| {
                for id in parts {
                    if let Some(part) = units.get_mut(id) {
                        part.complex.mRottingAwayTime = a as i32;
                    }
                }
            });
        }
        EE_UNITS_ACT_STOP => halt(&u, None),
        EE_UNITS_ACT_DEATH_EFFECT => {
            // `gEffectManager->CreateUnitEffect(theUnit, theClass->mDeathEffect, NULL, 0, 0, 0)`
            use crate::world::effects::{effects, EffectPlace, EffectRequest};
            effects().create(&EffectRequest {
                graphic_effect: death_effect,
                place: EffectPlace::Unit { unit, keeps_unit: false, tag_point: 0, goal_index: 0 },
            });
        }
        _ => {
            with_unit_mut(unit, |entry| {
                let c = &mut entry.complex;
                match code {
                    EE_UNITS_ACT_RESET_HEAL_SEARCH => {
                        // (a float setter's "when it differs" test: a -0.0 and 0.0 are equal)
                        let v = heal_delay.unwrap_or(0.0);
                        if c.mHealSearchTimer != v {
                            c.mHealSearchTimer = v;
                        }
                    }
                    EE_UNITS_ACT_SET_CONVERSION_START => c.mConversionStartTime = game_time as u32,
                    EE_UNITS_ACT_SET_FLIGHT_TIME_STATS => c.mFlightTime = stats_flight.unwrap_or(0),
                    EE_UNITS_ACT_SET_AMMUNITION => c.mAmmunition = ammunition.unwrap_or(0) as u32,
                    _ => {}
                }
            });
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_stores_preserve_action_and_update_digests() {
        use crate::world::unit::Unit;
        let mut world = crate::World::new();
        let mut target = Box::new(Unit::new(true));
        target.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        target.unit.mHitPoints = 37;
        target.complex.mF220 = -0.0;
        let (id, handle) = world.units_mut().insert(target, true);
        let (_, plain) = world.units_mut().insert(Box::new(Unit::new(false)), false);

        let mut expected = crate::units::notes::Notes::default();
        expected.action_begin(47);
        world.unit_diagnostics.notes.action_begin(47);
        for (code, a, b) in [
            (EE_UNITS_UPD_LAST_HIT_POINTS, 0, 1),
            (EE_UNITS_ACT_SET_WORK_TIMER, -3, 0),
            (EE_UNITS_UPD_SET_WORK_TIMER, 77, 8),
            (EE_UNITS_ACT_CLEAR_F220, 5, -1),
        ] {
            let edit = || UnitStore::decode(code, a).unwrap();
            let note = Some((code, a, b));
            assert!(!edit().apply_in(&mut world, plain, note));
            assert!(edit().apply_in(&mut world, handle, note));
        }
        expected.update(EE_UNITS_UPD_LAST_HIT_POINTS, 0, 1);
        expected.action(EE_UNITS_ACT_SET_WORK_TIMER, -3, 0);
        expected.update(EE_UNITS_UPD_SET_WORK_TIMER, 77, 8);
        expected.action(EE_UNITS_ACT_CLEAR_F220, 5, -1);
        let target = &world.units().get(id).unwrap().complex;
        assert_eq!(target.mLastHitPoints, 37);
        assert_eq!(target.mWorkTimer, 77);
        assert!(target.mF220.is_sign_negative());
        world.units_mut().remove(id);
        assert!(!UnitStore::LastHitPoints.apply_in(&mut world, handle, Some((EE_UNITS_UPD_LAST_HIT_POINTS, 0, 1))));
        let actual = &mut world.unit_diagnostics.notes;
        actual.action_end();
        actual.update_commit(47);
        expected.action_end();
        expected.update_commit(47);
        assert_eq!(actual.commit(11), expected.commit(11));
    }

    #[test]
    fn no_unit_reads_nothing() {
        with_read(|t| {
            assert_eq!(view_read(t, 0, 0, EE_UNITS_UPD_R_HIT_POINTS), None);
        });
    }

    #[test]
    fn bits_and_flags() {
        assert_eq!(bits(1.0), 0x3f80_0000);
        assert_eq!(b(true), 1);
        assert_eq!(b(false), 0);
    }
}
