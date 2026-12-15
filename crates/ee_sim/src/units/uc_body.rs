//! Unit-class behavior. Unit and class handles identify live records. Host reads return
//! owned values so the world borrow ends before actions, sounds or effects run.

use crate::combat::captured::FormulaTrace;
use crate::world::effects::{EffectCreated, EffectHandle, EffectPlace, EffectRequest, Provider};

/// The effect kinds `Heal` draws between the healer and its target, and those it puts on the target.
const HEAL_BETWEEN_KINDS: [u32; 5] = [0x14, 0x16, 0x21, 0x26, 0x40];
const HEAL_ON_TARGET_KINDS: [u32; 24] = [
    2, 3, 4, 5, 6, 7, 8, 9, 0xa, 0xd, 0xe, 0xf, 0x10, 0x12, 0x1e, 0x23, 0x24, 0x27, 0x28, 0x29, 0x2b, 0x2c, 0x3a, 0x3b,
];
/// `kActionAttackEnemyUnit`, `kActionAttackLocation`, `kActionWaitForReload`, `kActionResourcesRotting`,
/// `kActionUnitRotting`, `kActionAdvance`
const ACTION_ATTACK_ENEMY_UNIT: u32 = 2001;
const ACTION_ATTACK_LOCATION: u32 = 2002;
const ACTION_WAIT_FOR_RELOAD: u32 = 2021;
const ACTION_RESOURCES_ROTTING: u32 = 6001;
const ACTION_UNIT_ROTTING: u32 = 6002;
const ACTION_ADVANCE: u32 = 10003;

/// Immutable inputs used before the first physics or production callback.
/// Later statements must re-read any state those callbacks can change.
#[derive(Clone, Copy)]
pub struct UnitTick {
    pub(super) frame: u32,
    pub(super) on_map: bool,
    alive: bool,
    disabled: bool,
    standing_foundation: bool,
}

impl super::step::UnitStep<'_> {
    fn remember_frame(self, class: u64) -> Option<(u32, bool)> {
        let tick = UnitTick::read_and_remember(self.world.units_mut().get_mut(self.key?)?);
        Some((tick.frame, tick.physics(self.world, class)))
    }
}

/// Inputs resolved before production can run callbacks and replace the unit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ProductionTick {
    Disabled,
    Idle,
    Advance { time: i32, tick: i32, instant: bool },
}

impl ProductionTick {
    fn read(world: &crate::World, u: &crate::world::Unit) -> Self {
        if u.unit.mHitPoints <= 0 {
            return Self::Idle;
        }
        if u.complex.mIsDisabled {
            return Self::Disabled;
        }
        let time = u.complex.mProductionTime;
        let view = crate::world::WorldView::from_world(world);
        if time <= 0 || view.as_ref().is_some_and(|w| w.in_cinematic()) {
            return Self::Idle;
        }
        let tick = view.map_or(0, |w| w.tick_ms() as i32);
        let instant = u.rts.mPlayer.and_then(|id| world.player(id)).is_some_and(|p| p.fields.mInstantBuild);
        Self::Advance { time, tick, instant }
    }
}

impl UnitTick {
    fn physics(self, world: &crate::World, class: u64) -> bool {
        self.on_map && world.unit_classes().by_handle(class).is_some_and(|c| !c.links.mPhysicsModel.is_null())
    }

    pub(super) fn read(u: &crate::world::Unit) -> Self {
        let cx = &u.complex;
        let complex = crate::units::kinds::EE_UNIT_OBJECT_KINDS[u.rts.mObjectKind.mValue as usize]
            & crate::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT
            != 0;
        Self {
            frame: u.physical_model.frame,
            on_map: u.rts.mTileX != -10000,
            alive: u.unit.mHitPoints > 0,
            disabled: cx.mIsDisabled,
            standing_foundation: complex && cx.mIsFoundation && cx.mCurrentPhysicsAction != 2,
        }
    }
    pub(super) fn read_and_remember(u: &mut crate::world::Unit) -> Self {
        let start = Self::read(u);
        u.complex.mLastHitPoints = u.unit.mHitPoints;
        start
    }

    /// Animals and priests sample the frame before recording health. The
    /// physics test uses the dispatch class even when it differs from the unit's.
    pub(super) fn remember(h: &mut (impl UcHost + ?Sized), class: u64, unit: u64) -> (u32, bool) {
        if let Some(start) = h.remember_tick(class, unit) {
            return start;
        }
        let frame = h.animation_frame(unit);
        h.edit_unit(unit, UnitEdit::RememberHitPoints);
        (frame, h.class_profile(class).physics && h.tile_coords(unit)[0] != -10000)
    }

    pub(super) fn skip_armed(self) -> bool {
        self.alive && (self.disabled || self.standing_foundation)
    }
}

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TickCall {
    Physics(u64, u64),
    Orbitals(u64),
    Camouflage(u64, u64),
    Effects(u64, u64),
    Rot(u64),
    Resources(u64),
    CombatTimers(u64),
}

/// Inline unit changes. Each edit targets a single unit and finishes before
/// the next host call, which may change the unit, its class or its stats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnitEdit {
    Transform([[f32; 4]; 4]),
    CopyTransform(u64),
    Position(f32, f32, Option<f32>),
    KeepMapPosition,
    AdvanceOrbitals,
    AdvanceWheels,
    ModelFrame(u32),
    ModelScale(f32),
    Color(ee_base::math::types::GeColor),
    Collidable(bool),
    Hideable(bool),
    Command(Option<crate::ids::ActionHandle>),
    FireEffect(u32),
    AddGeneratedEffect(crate::ids::AreaEffectHandle),
    ClearReleasedEffects(crate::tech::area_effect::UnitEffectList),
    ProductionTime(i32),
    RottingTime(i32),
    RegenerationTimer(i32),
    PhysicsAction(u32),
    DisableCommands,
    Commandable(bool),
    Refuel(u64),
    AnimationPaused(bool),
    AnimationTime(u32),
    NextFrame(i32),
    AnimationFrame {
        next: i32,
        fraction: f32,
    },
    TrailTimer(i32),
    RememberHitPoints,
    RememberMaxHitPoints,
    OwnLauncher,
    Launcher(u64),
    Height(f32),
    /// Aircraft assign height unconditionally, including the sign of zero.
    FlightHeight(f32),
    ExitingUnit(i32),
    Facing(u32),
    Tinted(bool),
    Power(i32),
    SpendFaith(i32),
    HealDelayFrom(u64),
    LoadoutFrom(u64),
    RestoreBehavior,
    GatherBehavior,
    ResourceFrom(u64),
    PowerFromClass,
    LaunchTimers,
    Velocity(f32),
    FullSpeed,
    FlightTime(i32),
    WorkTimer(i32),
    ClearResourceAmount,
    ConversionEffect(u32),
    ClearConversionStart,
    Cloaked(u32),
    LaunchYaw(f32),
    GrowTime(u32),
    Contact(ee_base::math::types::Ge3DPoint),
    StartContact([f32; 3]),
    ProjectileStart([f32; 3]),
    RaiseToCruise(u64),
    Opacity(f32),
    Orientation(ee_base::math::types::GeOrientation),
    AngularVelocity(ee_base::math::types::GeOrientation),
    Roll(f32),
    HealEffect(u32),
    Camouflaged(bool),
    SpecialAttack(bool),
    Formation {
        slot: Option<u32>,
        rank: i32,
    },
    EmptyLoad(u32),
    BuilderDelta(i32),
    SearchTimer(i32),
    WakeTimer(i32),
    TurretAngle(usize, f32),
}

/// Only a successfully placed cheat unit recharges its linked complex part.
pub(super) fn ready_placed_unit(world: &mut crate::World, unit: u64) -> Option<()> {
    let parent = world.units().get_by_handle(unit)?;
    parent.rts.mTileNode?;
    let part = parent.unit.mComplexUnit?;
    let linked = world.units_mut().get_mut(part)?;
    linked.complex.mReloadTimer = 0;
    let stats = crate::ids::StatsHandle::opt_u64(linked.unit.mStats);
    let current = linked.complex.mPower;
    let power = world.upgrade(stats).map_or(0, |s| s.fields.mPower);
    if current != power {
        world.units_mut().get_mut(part)?.complex.mPower = power;
    }
    Some(())
}

pub(super) fn trail_remaining(time: i32, step: i32) -> i32 {
    time.wrapping_sub(step).max(0)
}

impl UnitEdit {
    pub(crate) fn apply_in(self, world: &mut crate::World, handle: u64) -> Option<()> {
        let id = world.units().id_of_handle(handle)?;
        let tick_seconds = match self {
            Self::AdvanceWheels | Self::AdvanceOrbitals => world.shared.clock.snapshot().map_or(0., |p| p.mTickSeconds),
            _ => 0.,
        };
        let u = world.units_mut().get_mut(id)?;
        let c = &mut u.complex;
        match self {
            Self::AdvanceWheels => {
                if c.mNumWheels == 0 {
                    return Some(());
                }
                let stats = u.unit.mStats?;
                let mut input = crate::units::cu_wheel::EeUnitsWheelIn {
                    scale: u.physical_model.scale,
                    mode: c.mCurrentPhysicsAction,
                    speed: c.mVelocity,
                    yaw: c.mAngularVelocity.yaw,
                    tick_seconds,
                    ..Default::default()
                };
                let fields = &world.upgrade(stats.raw_u64())?.fields;
                input.inverse_max_velocity = fields.mInverseMaxVelocity;
                input.inverse_max_angular_velocity = fields.mInverseMaxAngularVelocity;
                input.max_velocity = fields.mMaxVelocity;
                let c = &mut world.units_mut().get_mut(id)?.complex;
                for wheel in c.mWheels.iter_mut().take(c.mNumWheels as usize) {
                    input.angle = wheel.angle;
                    input.radius = wheel.radius;
                    wheel.angle = crate::units::cu_wheel::wheel_angle(&input);
                }
            }
            Self::AdvanceOrbitals => {
                for orb in c.mOrbitals.iter_mut().take(c.mNumOrbitals as usize) {
                    orb.angle = ee_base::math::um::advance_orbital(orb.angle, orb.speed, tick_seconds);
                }
            }
            Self::ResourceFrom(class) => {
                let fields = &world.unit_classes().by_handle(class)?.fields;
                let (kind, amount) = (fields.mResourceType as u32, fields.mResourceAmount);
                let dest = &mut world.units_mut().get_mut(id)?.unit;
                dest.mResourceType = kind;
                if kind != 0 {
                    dest.mResourceAmount = amount;
                }
            }
            Self::PowerFromClass => {
                let class = u.unit.mUnitClass?;
                let power = world.class(class)?.fields.mPower;
                world.units_mut().get_mut(id)?.complex.mPower = power;
            }
            Self::LaunchTimers => {
                let class = c.mLauncherClass?;
                let delay = world.class(class)?.fields.mMissileDelayTime;
                let fields = &mut world.units_mut().get_mut(id)?.complex;
                fields.mFlightTime = delay;
                fields.mCloaked = 300_000;
            }
            Self::Velocity(_) | Self::FullSpeed => {
                let stats = u.unit.mStats?;
                let fields = &world.upgrade(stats.raw_u64())?.fields;
                let speed = if let Self::Velocity(v) = self { v } else { fields.mMaxVelocity };
                let bc = fields.mBC;
                crate::units::cu_inline::set_velocity(&mut world.units_mut().get_mut(id)?.complex, bc, speed);
            }
            Self::FlightTime(t) => c.mFlightTime = t,
            Self::WorkTimer(t) => c.mWorkTimer = t,
            Self::ClearResourceAmount => u.unit.mResourceAmount = 0,
            Self::ConversionEffect(v) => c.mConversionEffect.mValue = v,
            Self::ClearConversionStart => c.mConversionStartTime = 0,
            Self::Cloaked(v) => c.mCloaked = v,
            Self::LaunchYaw(yaw) => c.mLaunchYaw = yaw,
            Self::GrowTime(v) => c.mGrowTime = v,
            Self::Contact(p) => c.mInitialContactLocation = p,
            Self::ProjectileStart([x, y, z]) => {
                let start = &mut c.mProjectileStart;
                if start.x != x || start.y != y || start.z != z {
                    *start = ee_base::math::types::Ge3DPoint { x, y, z };
                }
            }
            Self::StartContact([x, y, z]) => {
                let p = ee_base::math::types::Ge3DPoint { x, y, z };
                if c.mInitialContactLocation != p {
                    c.mInitialContactLocation = p;
                }
                if c.mInitialContactHeading != 0.0 {
                    c.mInitialContactHeading = 0.0;
                }
            }
            Self::RaiseToCruise(class) => {
                let cruise = world.unit_classes().by_handle(class)?.fields.mCruiseAltitude;
                let height = &mut world.units_mut().get_mut(id)?.complex.mHeight;
                if *height < cruise {
                    *height = cruise;
                }
            }
            Self::Opacity(v) => c.mOpacity = v,
            Self::Orientation(v) => c.mOrientation = v,
            Self::AngularVelocity(v) => c.mAngularVelocity = v,
            Self::Roll(v) => {
                if c.mF220 != v {
                    c.mF220 = v;
                }
            }
            Self::HealEffect(v) => c.mHealEffect.mValue = v,
            Self::Camouflaged(v) => c.mCamouflageTimer = (c.mCamouflageTimer & 0x7fff_ffff) | (u32::from(v) << 31),
            Self::SpecialAttack(v) => c.mIsSpecialAttack = v,
            Self::Formation { slot, rank } => {
                if let Some(slot) = slot {
                    c.mFormationSlot = slot;
                }
                c.mFormationRank = rank;
            }
            Self::EmptyLoad(resource) => {
                u.unit.mResourceAmount = 0;
                u.unit.mResourceType = resource;
            }
            Self::BuilderDelta(delta) => c.mNumBuilders = c.mNumBuilders.wrapping_add(delta),
            Self::SearchTimer(timer) => c.mTargetSearchTimer = timer,
            Self::WakeTimer(v) => c.mWakeTimer = v,
            Self::TurretAngle(i, v) => c.mTurretAngles[i] = v,
            Self::Launcher(class) => {
                let launcher = world.unit_classes().id_of_handle(class);
                world.units_mut().get_mut(id)?.complex.mLauncherClass = launcher;
            }
            Self::RememberMaxHitPoints => {
                let stats = world.units().get(id)?.unit.mStats?;
                let hp = world.upgrade(stats.raw_u64())?.fields.mMaxHitPoints;
                world.units_mut().get_mut(id)?.complex.mLastHitPoints = hp;
            }
            Self::HealDelayFrom(class) => {
                let delay = world.unit_classes_mut().by_handle_mut(class)?.fields.mHealDelay;
                world.units_mut().get_mut(id)?.complex.mHealSearchTimer = delay;
            }
            Self::LoadoutFrom(class) => {
                let base = world.unit_classes_mut().by_handle_mut(class)?;
                let (ammo, behavior) = (base.fields.mAmmunition, base.links.mBehavior);
                let u = &mut world.units_mut().get_mut(id)?.complex;
                u.mAmmunition = ammo as u32;
                u.mBehavior = behavior;
            }
            Self::GatherBehavior => u.complex.mBehavior = crate::world::unit_fields::behavior_id_from_index(5),
            Self::RestoreBehavior => {
                let class = world.units().get(id)?.unit.mUnitClass?;
                let behavior = world.class(class)?.links.mBehavior;
                world.units_mut().get_mut(id)?.complex.mBehavior = behavior;
            }
            Self::CopyTransform(src) => {
                let matrix = world.units().get_by_handle(src).map_or([[0.; 4]; 4], |s| s.physical_model.location.m);
                world.units_mut().get_mut(id)?.physical_model.location.m = matrix;
            }
            Self::Transform(matrix) => u.physical_model.location.m = matrix,
            Self::Position(x, y, z) => {
                let m = &mut u.physical_model.location.m;
                m[0][3] = x;
                m[1][3] = y;
                if let Some(z) = z {
                    m[2][3] = z;
                }
            }
            Self::KeepMapPosition => {
                let m = &u.physical_model.location.m;
                c.mLastMapPosition = ee_base::math::types::Ge3DPoint { x: m[0][3], y: m[1][3], z: m[2][3] };
            }
            Self::ModelFrame(frame) => u.physical_model.frame = frame,
            Self::ModelScale(scale) => u.physical_model.scale = scale,
            Self::Color(color) if c.mColor != color => c.mColor = color,
            Self::Color(_) => {}
            Self::Collidable(v) => c.mIsCollidable = i32::from(v),
            Self::Hideable(v) => c.mCanBeHidden = v,
            Self::Command(action) => c.mCommand = action,
            Self::AddGeneratedEffect(effect) => c.mAreaEffects.items.push(effect),
            Self::ClearReleasedEffects(kind) => kind.get_mut(c).clear(),
            Self::FireEffect(handle) => c.mFireEffect.mValue = handle,
            Self::ProductionTime(time) => c.mProductionTime = time,
            Self::RottingTime(time) => c.mRottingAwayTime = time,
            Self::RegenerationTimer(time) => c.mRegenerationTimer = time,
            Self::PhysicsAction(action) => c.mCurrentPhysicsAction = action,
            Self::Commandable(allowed) => c.mIsCommandable = allowed,
            Self::Refuel(class) => {
                let stats = u.unit.mStats;
                let flight = stats.and_then(|s| world.upgrade(s.raw_u64())).map(|s| s.fields.mFlightTime);
                let ammo = world
                    .unit_classes()
                    .by_handle(class)
                    .filter(|c| !c.fields.mIsParatrooperBomber)
                    .map(|c| c.fields.mAmmunition as u32);
                let aircraft = &mut world.units_mut().get_mut(id)?.complex;
                if let Some(time) = flight {
                    aircraft.mFlightTime = time;
                }
                if let Some(amount) = ammo {
                    aircraft.mAmmunition = amount;
                }
            }
            Self::DisableCommands => c.mIsCommandable = false,
            Self::AnimationPaused(paused) => c.mIsAnimationPaused = paused,
            Self::AnimationTime(time) => c.mAnimationTime = time,
            Self::NextFrame(frame) => c.mNextFrame = frame,
            Self::AnimationFrame { next, fraction } => {
                if c.mAnimationFraction != fraction {
                    c.mAnimationFraction = fraction;
                }
                c.mNextFrame = next;
            }
            Self::TrailTimer(time) => c.mTrailEffectTimer = time,
            Self::RememberHitPoints => c.mLastHitPoints = u.unit.mHitPoints,
            Self::OwnLauncher => c.mLauncherClass = u.unit.mUnitClass,
            // Preserve the sign of zero when the previous and new heights compare equal.
            Self::Height(height) if c.mHeight != height => c.mHeight = height,
            Self::Height(_) => {}
            Self::FlightHeight(height) => c.mHeight = height,
            Self::ExitingUnit(id) => c.mExitingUnitID = id,
            Self::Facing(facing) => c.mFacing = facing,
            Self::Tinted(tinted) => c.mIsTinted = tinted,
            Self::SpendFaith(cost) => c.mPower = c.mPower.wrapping_sub(cost),
            Self::Power(power) => c.mPower = power,
        }
        if matches!(self, Self::Transform(_) | Self::CopyTransform(_) | Self::Position(..)) {
            let target = world.units().get(id)?;
            if target.rts.mInUnitStore {
                let m = &target.physical_model.location.m;
                let saved = target.rts.mUnitID;
                let bits = [m[0][3], m[1][3], m[2][3]].map(f32::to_bits);
                world.unit_store.set_location(saved, handle, bits);
            }
        }
        Some(())
    }
}

/// The model being edited. Editor commands identify their parent by its
/// live RTS ID. Resolve the parent and its complex part in the same arena.
pub enum EditTarget {
    Direct(u64),
    EditorUnit(u32),
}

impl EditTarget {
    /// Update the model and mirror its translation to the owning store entry.
    pub fn set_transform(self, matrix: [[f32; 4]; 4]) -> Option<()> {
        self.edit(&mut crate::units::eu_more::Game, UnitEdit::Transform(matrix))
    }

    fn resolve(self, world: &crate::World) -> Option<u64> {
        let parent = match self {
            Self::Direct(unit) => return Some(unit),
            Self::EditorUnit(id) => crate::units::ffi::resolve_unit_in(world, id)?,
        };
        world.units().handle_of(parent.unit.mComplexUnit?)
    }

    /// Resolve editor links against the same arena as the model write.
    pub(super) fn edit(self, records: &mut impl crate::units::eu_more::UnitRecords, edit: UnitEdit) -> Option<()> {
        if matches!(self, Self::Direct(0)) {
            return None;
        }
        records.records(|world| edit.apply_in(world, self.resolve(world)?))
    }
}

/// A dying unit's owner launches the spawn at its container, or at itself.
pub struct DeathSpawn {
    pub class: u64,
    pub owner: Option<u32>,
    pub position: [f32; 3],
    pub tile: [i32; 2],
}

/// A positional sound, with the initiating class retained for virtual sound projection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UnitSound {
    pub class: u64,
    pub unit: u64,
    pub sound: u64,
}

/// Resolve the published player slot and class before loading buttons.
/// Keep the publication token, not a map reference or world borrow, so
/// later ground queries see map changes made by creation callbacks.
#[derive(Default)]
pub struct PlacementWorld {
    publication: Option<crate::world::WorldRead>,
    pub player: u64,
    pub land_building: bool,
}

impl PlacementWorld {
    pub(super) fn map(&self) -> u64 {
        self.publication
            .as_ref()
            .and_then(|token| token.view())
            .and_then(|world| world.map())
            .map_or(0, |map| map.handle())
    }
}

struct PlacementForClass(u64);

impl super::player::PlayerQuery for PlacementForClass {
    type Output = PlacementWorld;
    fn read(self, world: &crate::World, player: u64) -> PlacementWorld {
        let token = crate::world::view::WorldPublication::from_world(world).read();
        // A pending class need not occupy a registered slot yet.
        let land_building = super::rec::class_view(&token, self.0)
            .is_some_and(|class| super::cls_dispatch::is_land_building(class.category() as usize));
        PlacementWorld { publication: Some(token), player, land_building }
    }
}

#[test]
fn placement_keeps_the_resolved_player_and_pending_class() {
    use super::player::PlayerQuery;
    let mut world = crate::World::new();
    let pending = world.unit_classes_mut().alloc_pending();
    world.unit_classes_mut().by_handle_mut(pending).unwrap().fields.mCategory = 2;
    let placement = PlacementForClass(pending).read(&world, 71);
    assert_eq!(placement.player, 71);
    assert!(placement.land_building);
    assert_eq!(placement.map(), 0);
    assert!(!PlacementForClass(0).read(&world, 0).land_building);
}

/// The passenger count is fixed after the timer capture. The occupants are
/// resolved again after each heal, which can run other gameplay callbacks.
pub struct GarrisonScan {
    pub(super) carrier: u64,
    slots: Option<core::ops::Range<u32>>,
}

impl GarrisonScan {
    pub(super) fn new(carrier: u64) -> Self {
        Self { carrier, slots: None }
    }

    pub(super) fn remaining(&mut self, count: u32) -> &mut core::ops::Range<u32> {
        self.slots.get_or_insert(0..count)
    }

    pub(super) fn finished(&self) -> bool {
        self.slots.as_ref().is_some_and(|r| r.is_empty())
    }

    pub(super) fn next_in(&mut self, w: &crate::World, unit: u64) -> Option<(u64, crate::combat::EeCombatHealIn)> {
        let u = crate::units::rec::unit_in(w, unit)?;
        let healer_stats = w.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats))?;
        self.remaining(u.complex.mCargo.len() as u32).find_map(|index| {
            let target = w.units().get((*u.complex.mCargo.get(index as usize)?)?)?;
            let target_stats = w.upgrade(crate::ids::StatsHandle::opt_u64(target.unit.mStats))?;
            Some((
                target.as_handle(),
                crate::combat::EeCombatHealIn {
                    hit_points: target.unit.mHitPoints,
                    healing: healer_stats.fields.mHealingPoints,
                    max_hit_points: target_stats.fields.mMaxHitPoints,
                },
            ))
        })
    }
}

/// Data and operations consumed by unit-class behavior.
pub trait UcHost {
    fn animation_input(
        &mut self,
        class: u64,
        unit: u64,
    ) -> (Option<crate::units::animate::EeUnitsAnimateIn>, std::sync::Arc<ee_base::random::RandomStream>) {
        crate::units::uc_anim::AnimationSnapshot::for_tick(class, unit)
    }
    fn animation_clock(&mut self, class: u64, unit: u64, input: &mut crate::units::animate::EeUnitsAnimateIn) {
        crate::units::uc_anim::AnimationSnapshot::sample(class, unit).apply_clock(input);
    }
    fn fires_over_walls(&mut self, unit: u64) -> bool {
        crate::world::RecordRead::scope(|t| {
            Some(crate::units::rec::unit_view(t, unit)?.stats()?.upgrade().fields.mCanFireOverWalls)
        })
        .unwrap_or_default()
    }
    #[cfg(not(test))]
    fn cold_enough_for_breath(&mut self, unit: u64, environment: &crate::world::environment::Environment) -> bool {
        use crate::units::uc_anim::BreathWeather;
        let weather = crate::units::step::UnitStep::live(unit, |step| {
            let time = crate::world::WorldView::from_world(step.world).map_or(0.0, |w| w.fields().get().mTimeOfDay);
            step.breath_weather(time)
        });
        match weather {
            BreathWeather::Cold => true,
            BreathWeather::CheckStorm(tile) => environment.in_snow(tile),
            BreathWeather::MissingUnit => false,
        }
    }
    fn update_horse_breath(&mut self, unit: u64, state: u32) {
        #[cfg(not(test))]
        {
            let model = crate::units::host_fwd::unit_model_state(unit);
            if model
                .assets
                .graphics
                .part(
                    model.handle,
                    state as u8 as usize,
                    crate::geom::graphic::Tags::Kind(crate::units::uc_anim::TAGS_HORSE_BREATH),
                )
                .tag_count
                .is_none()
                || !self.cold_enough_for_breath(unit, &model.assets.environment)
                || !self.seen_by_current(unit)
            {
                return;
            }
            let graphic_effect = model
                .assets
                .graphic_effects
                .get(crate::game_ids::EEGraphicEffectID::kGraphicEffectHorseBreathUnits as u32)
                as u64;
            self.create_effect_at(
                model.assets.effects,
                EffectRequest { graphic_effect, place: EffectPlace::BetweenUnits { from: unit, to: unit } },
            );
        }
        #[cfg(test)]
        panic!("unexpected horse breath {unit} {state}")
    }
    fn animation_state(&mut self, unit: u64) -> u32 {
        crate::units::rec::with_unit(unit, |u| u.complex.mAnimation).unwrap_or_default()
    }
    fn animation_paused(&mut self, unit: u64) -> bool {
        crate::units::rec::with_unit(unit, |u| u.complex.mIsAnimationPaused).unwrap_or_default()
    }
    fn set_model_frame(&mut self, unit: u64, frame: u32) {
        #[cfg(not(test))]
        crate::units::cu_small::set_animation_frame(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            i64::from(frame),
        );
        #[cfg(test)]
        self.edit_unit(unit, UnitEdit::ModelFrame(frame));
    }
    /// Arena-backed hosts return the initial fields under a single borrow.
    fn armed_tick(&mut self, _class: u64, _unit: u64) -> Option<(UnitTick, bool)> {
        None
    }
    #[cfg(not(test))]
    fn production_tick(&mut self, unit: u64) -> ProductionTick;
    #[cfg(test)]
    fn production_tick(&mut self, unit: u64) -> ProductionTick {
        if self.building_disabled(unit) && self.living(unit) {
            return ProductionTick::Disabled;
        }
        let time = self.production_time(unit);
        if time > 0 && self.living(unit) && !self.cinematic() {
            ProductionTick::Advance { time, tick: self.tick_ms(), instant: self.instant_build(unit) }
        } else {
            ProductionTick::Idle
        }
    }
    /// Save health and return the frame and physics eligibility in one turn.
    fn remember_tick(&mut self, _class: u64, _unit: u64) -> Option<(u32, bool)> {
        None
    }

    fn animation_frame(&mut self, unit: u64) -> u32 {
        crate::units::rec::with_unit(unit, |u| u.physical_model.frame).unwrap_or_default()
    }
    fn foundation(&mut self, unit: u64) -> bool {
        use crate::units::kinds::{EE_OBJECT_KIND_COMPLEX_UNIT, EE_UNIT_OBJECT_KINDS};
        crate::units::rec::with_unit(unit, |u| {
            let complex = EE_UNIT_OBJECT_KINDS[u.rts.mObjectKind.mValue as usize] & EE_OBJECT_KIND_COMPLEX_UNIT != 0;
            complex && u.complex.mIsFoundation
        })
        .unwrap_or(false)
    }
    /// Apply the transformation and let the movement code repair an off-map position.
    fn update_unit_tile(&mut self, unit: u64, matrix: &[[f32; 4]; 4]) {
        #[cfg(not(test))]
        crate::units::uu_body::game::update_tile(unit, matrix);
        #[cfg(test)]
        panic!("unexpected placement for {unit}: {matrix:?}");
    }
    fn step_physics(&mut self, class: u64, unit: u64) {
        #[cfg(not(test))]
        {
            crate::units::pm::step_of_class(class, unit)
        }
        #[cfg(test)]
        panic!("unexpected step_physics for {class}, {unit}")
    }
    fn advance_orbitals(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::units::uc_rest::update_orbitals(&mut crate::units::uc_body::game::Game::default(), unit)
        }
        #[cfg(test)]
        panic!("unexpected advance_orbitals for {unit}")
    }
    fn advance_camouflage(&mut self, class: u64, unit: u64) {
        #[cfg(not(test))]
        {
            crate::units::cls_status_host::ee_units_st_camouflage(class, unit)
        }
        #[cfg(test)]
        panic!("unexpected advance_camouflage for {class}, {unit}")
    }
    fn advance_effects(&mut self, class: u64, unit: u64) {
        #[cfg(not(test))]
        {
            crate::units::uck_kinds::game::update_effects(class, unit)
        }
        #[cfg(test)]
        panic!("unexpected advance_effects for {class}, {unit}")
    }
    fn advance_rot(&mut self, unit: u64) -> i32 {
        #[cfg(not(test))]
        {
            crate::units::ucp_people::game::rotting_time(unit)
        }
        #[cfg(test)]
        panic!("unexpected advance_rot for {unit}")
    }
    fn decay_resources(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::units::ucp_people::game::resources_rotting(unit)
        }
        #[cfg(test)]
        panic!("unexpected decay_resources for {unit}")
    }
    fn advance_combat_timers(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::units::ucp_people::game::combat_timers(unit)
        }
        #[cfg(test)]
        panic!("unexpected advance_combat_timers for {unit}")
    }
    fn projectile_class(&mut self, class: u64) -> u64 {
        self.class_profile(class).projectile
    }
    fn shot(&mut self, class: u64, unit: u64) -> super::uc_create::Shot {
        #[cfg(not(test))]
        return super::step::UnitStep::live(unit, |step| step.shot(class));
        #[cfg(test)]
        panic!("unexpected shot {class} {unit}")
    }
    fn weapon_tag(&mut self, unit: u64) -> u32 {
        crate::units::rec::with_unit(unit, |u| u.complex.mWeaponTagPoint).unwrap_or_default()
    }
    fn turret_yaw(&mut self, unit: u64, index: usize) -> f32 {
        crate::units::rec::with_unit(unit, |u| u.complex.mTurretAngles[index]).unwrap_or_default()
    }
    fn unit_stats_scale(&mut self, unit: u64) -> f32 {
        crate::world::RecordRead::scope(|t| crate::units::rec::unit_view(t, unit)?.stats().map(|stats| stats.scale()))
            .unwrap_or_default()
    }

    /// Read turret stats and the owning simulation's step together.
    fn turret_motion(&mut self, unit: u64) -> (f32, f32, f32) {
        super::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
            let (scale, rate) = target.stats().map_or((0., 0.), |u| (u.mScale, u.mTurretMaxAngularVelocity));
            let seconds = target.world.shared.clock.snapshot().map_or(0., |p| p.mTickSeconds);
            (scale, rate, seconds)
        })
    }
    fn turret_parts(&mut self, unit: u64) -> Vec<crate::units::turret::EeUnitsTurretPart> {
        #[cfg(not(test))]
        {
            let model = crate::units::host_fwd::unit_model_state(unit);
            let graphics = &model.assets.graphics;
            (0..graphics.turret_count(model.handle))
                .map(|index| {
                    let mut part = crate::units::turret::EeUnitsTurretPart::default();
                    if let Some(geometry) = graphics.turret(model.handle, index) {
                        part.position = geometry.position;
                        part.transform = geometry.transform;
                    }
                    part.angle = self.turret_yaw(unit, index);
                    part
                })
                .collect()
        }
        #[cfg(test)]
        panic!("unexpected turret read for unit {unit}")
    }
    fn advancing_attack_frame(&mut self, unit: u64, index: u32, advanced: bool) -> Option<u32> {
        let frame = self.animation_frame(unit);
        (self.animation_state(unit) == index && advanced && !self.animation_paused(unit)).then_some(frame)
    }
    fn attack_animation(&mut self, unit: u64) -> crate::units::animate::EeUnitsAnimateIn {
        let mut frames = crate::units::animate::EeUnitsAnimateIn::default();
        crate::units::uc_anim::animation_model(unit, crate::units::uc_anim::FrameSet::Attack, &mut frames);
        frames
    }
    fn fire_shot(&mut self, class: u64, unit: u64) {
        #[cfg(not(test))]
        crate::units::ucn_noted::ee_units_ucn_fire_shot(class, unit);
        #[cfg(test)]
        panic!("unexpected shot for class {class} unit {unit}")
    }

    fn unit_is_wall(&mut self, unit: u64) -> bool {
        crate::units::rec::with_unit_class(unit, |_, c| c.fields.mIsWall).unwrap_or_default()
    }
    fn unit_can_fly(&mut self, unit: u64) -> bool {
        crate::units::rec::with_unit_class(unit, |_, c| c.fields.mCanFly).unwrap_or_default()
    }
    fn computer_controlled(&mut self, unit: u64) -> bool {
        crate::world::RecordRead::scope(|t| {
            crate::units::rec::unit_view(t, unit)
                .and_then(|u| u.player())
                .is_some_and(|p| p.computer_player_handle() != 0)
        })
    }
    fn launch_projectile(&mut self, class: u64, unit: u64, location: [f32; 3]) {
        #[cfg(not(test))]
        crate::units::uck_dispatch::game::launch_projectile(class, unit, location);
        #[cfg(test)]
        panic!("unexpected launch {class} {unit} {location:?}");
    }
    fn flight_height(&mut self, unit: u64) -> f32 {
        crate::world::RecordRead::scope(|t| crate::units::rec::unit_view(t, unit).map(|v| v.height()))
            .unwrap_or_default()
    }
    fn restore_health(&mut self, unit: u64) {
        if let Some(max) =
            crate::world::RecordRead::scope(|t| Some(crate::units::rec::unit_view(t, unit)?.stats()?.max_hit_points()))
        {
            self.set_unit_hit_points(unit, max as i32);
        }
    }
    fn farm_type(&mut self, player: u64) -> u32 {
        #[cfg(not(test))]
        {
            crate::units::uc_host_fwd::farm_type(player)
        }
        #[cfg(test)]
        {
            panic!("unexpected farm_type {player:?}")
        }
    }
    fn farm_owner(&mut self, player: u64, class: u64) -> Option<u32> {
        #[cfg(not(test))]
        {
            crate::units::uc_host_fwd::farm_owner(player, class)
        }
        #[cfg(test)]
        {
            panic!("unexpected farm_owner {player:?} {class:?}")
        }
    }
    fn move_unit_to(&mut self, unit: u64, xy: [i32; 2]) {
        #[cfg(not(test))]
        {
            crate::units::eu_body::game::move_to(unit, (i64::from(xy[0]), i64::from(xy[1])), true);
        }
        #[cfg(test)]
        {
            panic!("unexpected move_unit_to {unit:?} {xy:?}")
        }
    }
    fn closest_launch_tile(&mut self, point: [f32; 3]) -> [i32; 2] {
        #[cfg(not(test))]
        {
            let (_, x, y) = crate::terrain::ground::closest_tile(point);
            [x, y]
        }
        #[cfg(test)]
        {
            panic!("unexpected closest_launch_tile {point:?}")
        }
    }
    fn special_shot(&mut self, unit: u64, flaming: bool) -> super::uc_create::SpecialShot {
        #[cfg(not(test))]
        return super::step::UnitStep::live(unit, |step| step.special_shot(flaming));
        #[cfg(test)]
        panic!("unexpected special shot check {unit} {flaming}")
    }
    fn can_attack_target(&mut self, unit: u64, target: u64) -> bool {
        #[cfg(not(test))]
        {
            crate::units::host_fwd::can_attack_class(unit, crate::units::rec::unit_class_handle(target))
        }
        #[cfg(test)]
        {
            panic!("unexpected can_attack_target {unit:?} {target:?}")
        }
    }
    fn transfer_passengers(&mut self, from: u64, to: u64) {
        #[cfg(not(test))]
        {
            crate::units::uu_body::game::transfer_passengers(to, from);
        }
        #[cfg(test)]
        {
            panic!("unexpected transfer_passengers {from:?} {to:?}")
        }
    }
    fn stray_distance(&mut self) -> f32 {
        #[cfg(not(test))]
        {
            crate::units::host_fwd::world_float(crate::units::uc_create::WORLD_TILE_STRAY_DISTANCE as u32)
        }
        #[cfg(test)]
        {
            panic!("unexpected stray_distance ")
        }
    }

    #[cfg(test)]
    fn tick_ms(&mut self) -> i32 {
        0
    }

    /// Returns true while a previous trail is still counting down.
    #[cfg(not(test))]
    fn advance_trail(&mut self, unit: u64) -> bool;
    #[cfg(test)]
    fn advance_trail(&mut self, unit: u64) -> bool {
        panic!("unexpected trail tick for {unit}")
    }
    fn wake_timer(&mut self, unit: u64) -> i32 {
        crate::units::rec::with_unit(unit, |u| u.complex.mWakeTimer).unwrap_or_default()
    }
    fn physical_scale(&mut self, unit: u64) -> f32 {
        #[cfg(not(test))]
        {
            crate::units::host_fwd::unit_scale(unit)
        }
        #[cfg(test)]
        panic!("unexpected model scale for {unit}")
    }
    /// Emit first, then consult the class again for the reset delay.
    fn emit_trail(&mut self, class: u64, unit: u64) -> Option<i32> {
        #[cfg(not(test))]
        {
            let trail = crate::units::uc_view::ClassEffect::trail(class)?;
            crate::units::host_fwd::create_unit_effect(trail.provider, unit, trail.handle, false);
            Some(crate::units::uc_view::ClassEffect::trail(class)?.fields().mTime1 as i32)
        }
        #[cfg(test)]
        panic!("unexpected trail for {class}, {unit}")
    }
    fn ripple_step(&mut self, class: u64, unit: u64) -> Option<crate::units::uc_anim::RippleStep> {
        #[cfg(not(test))]
        {
            crate::units::uc_anim::RippleStep::read(class, unit)
        }
        #[cfg(test)]
        panic!("unexpected ripple timing for {class}, {unit}")
    }
    #[cfg(not(test))]
    fn ripple_points(&mut self, unit: u64) -> usize;
    #[cfg(test)]
    fn ripple_points(&mut self, unit: u64) -> usize {
        panic!("unexpected ripple points for {unit}")
    }
    #[cfg(not(test))]
    fn ripple_offset(&mut self, unit: u64, index: usize) -> ee_base::math::types::Ge3DPoint;
    #[cfg(test)]
    fn ripple_offset(&mut self, unit: u64, index: usize) -> ee_base::math::types::Ge3DPoint {
        panic!("unexpected ripple point {index} for {unit}")
    }
    fn emit_ripple(&mut self, class: u64, at: &ee_base::math::types::GeTransformation) {
        #[cfg(not(test))]
        {
            if let Some(ripple) = crate::units::uc_view::ClassEffect::ripple(class) {
                ripple
                    .provider
                    .create(&EffectRequest { graphic_effect: ripple.handle, place: EffectPlace::Transformation(*at) });
            }
        }
        #[cfg(test)]
        panic!("unexpected ripple for {class} at {:?}", at.m);
    }
    fn unit_velocity(&mut self, unit: u64) -> f32 {
        crate::units::rec::with_unit(unit, |u| u.complex.mVelocity).unwrap_or_default()
    }
    fn ground_attack(&mut self, location: [f32; 3]) -> u64 {
        crate::units::goal_calls::attack_ground(false, location)
    }
    fn assign_unit_goal(&mut self, unit: u64, goal: u64) {
        #[cfg(not(test))]
        crate::units::goals::ee_units_unit_set_goal(unit, goal, false, 0);
        #[cfg(test)]
        panic!("unexpected goal {goal} on {unit}");
    }
    fn set_projectile_owner(&mut self, shot: u64, owner: u64) {
        #[cfg(not(test))]
        crate::units::u12a_small::set_owner(&mut crate::units::cu_body::game::Game::default(), shot, owner);
        #[cfg(test)]
        panic!("unexpected projectile {shot} owned by {owner}");
    }
    fn death_spawn(&mut self, class: u64, unit: u64) -> Option<DeathSpawn> {
        (crate::units::unit_queries::UnitQueries { class, unit }).inspect_target(|target| target.dispatch()?.spawn())
    }
    fn muzzle_flash(&mut self, unit: u64) -> Option<(Provider, u64)> {
        crate::units::rec::with_unit_and_class(unit, |world, _, class| {
            let flash = class?.links.mMuzzleFlashEffect.raw() as u64;
            (flash != 0).then_some((world.shared.effects, flash))
        })
        .flatten()
    }
    fn new_attack_goal(&mut self, unit: u64, target: u64) -> u64 {
        crate::units::goal_calls::attack(false, unit, target, false)
    }
    fn remains_site(&mut self, class: u64, unit: u64) -> Option<crate::units::uc_create::RemainsSite> {
        (crate::units::unit_queries::UnitQueries { class, unit }).inspect_target(|target| target.dispatch()?.remains())
    }
    fn place_death_class(&mut self, class: u64, unit: u64) {
        #[cfg(not(test))]
        {
            if let Some((death, owner, tile)) = (crate::units::unit_queries::UnitQueries { class, unit })
                .inspect_target(|target| target.dispatch()?.immediate())
            {
                crate::units::uck_dispatch::game::create_unit(death, 0, tile, owner, false);
            }
        }
        #[cfg(test)]
        panic!("unexpected death class {class} {unit}")
    }
    fn death_sound(&mut self, unit: u64) -> crate::units::audio::Cue {
        #[cfg(not(test))]
        {
            use crate::units::cu_records::RecordQuery;
            crate::units::audio::UnitCue::Death.live(unit)
        }
        #[cfg(test)]
        panic!("unexpected death sound for {unit}")
    }
    fn play_death_sound(&mut self, sound: crate::units::audio::Cue, parameters: [f32; 3]) {
        sound.play(crate::units::audio::Playback::Spatial(parameters));
    }
    fn building_disabled(&mut self, unit: u64) -> bool {
        crate::units::rec::with_unit(unit, |u| u.complex.mIsDisabled).unwrap_or(false)
    }
    fn complete_research(&mut self, unit: u64) -> Option<u64> {
        crate::units::tech_cases::complete_research(unit)
    }
    fn continue_production(&mut self, unit: u64) {
        #[cfg(not(test))]
        if crate::units::rec::with_unit(unit, |u| u.complex.mProductionTime == 0 && !u.complex.mBuildQueue.is_empty())
            .unwrap_or(false)
        {
            crate::units::cu_body::start_production(&mut crate::units::cu_body::game::Game::default(), unit);
        }
        #[cfg(test)]
        panic!("unexpected production queue {unit}")
    }
    fn finish_production(&mut self, class: u64, unit: u64, made: u64) -> bool {
        #[cfg(not(test))]
        {
            crate::units::uc_produce::produce_unit(&mut game::Game::default(), class, unit, made, true)
        }
        #[cfg(test)]
        panic!("unexpected production {class} {unit} {made}")
    }
    fn is_land_building(&mut self, class: u64) -> bool {
        crate::units::cls_dispatch::class_is_land_building(class)
    }
    fn spawn_at(&mut self, class: u64, creator: Option<u64>, m: [[f32; 4]; 4], player: i32) -> u64 {
        #[cfg(not(test))]
        {
            crate::units::uck_dispatch::game::create_unit_at(
                class,
                creator.unwrap_or_default(),
                Some(m),
                i64::from(player),
                0,
            ) as u64
        }
        #[cfg(test)]
        panic!("unexpected placement {class} {creator:?} {m:?} {player}")
    }
    fn spawn_on_tile(&mut self, class: u64, creator: Option<u64>, tile: [i32; 2], player: i32) -> u64 {
        #[cfg(not(test))]
        {
            crate::units::uck_dispatch::game::create_unit(class, creator.unwrap_or_default(), tile, player, false)
                as u64
        }
        #[cfg(test)]
        panic!("unexpected tile placement {class} {creator:?} {tile:?} {player}")
    }
    fn allocate_unit(&mut self, class: u64, player: u64, placement: crate::units::uc_create::Placement) -> u64 {
        #[cfg(not(test))]
        match placement {
            crate::units::uc_create::Placement::Tile(tile) => {
                crate::units::eu_more::game::create_unit(class, tile, player)
            }
            crate::units::uc_create::Placement::Complex { matrix, queues } => {
                crate::units::u12a_small::game::cu_create_init(class, &matrix, player, queues)
            }
        }
        #[cfg(test)]
        panic!("unexpected allocation {class} {player} {placement:?}")
    }
    #[cfg(not(test))]
    fn created(&mut self, class: u64, event: crate::units::uc_create::CreationEvent);
    #[cfg(test)]
    fn created(&mut self, class: u64, event: crate::units::uc_create::CreationEvent) {
        panic!("unexpected creation event {class} {event:?}");
    }
    fn placement_world(&mut self, class: u64, slot: usize) -> PlacementWorld {
        use super::player::PlayerQuery;
        PlacementForClass(class).query(super::player_units::Roster::Slot(slot))
    }
    fn project_ground(&mut self, map: u64, point: [f32; 3]) -> [f32; 3] {
        #[cfg(test)]
        panic!("unexpected map projection {map} {point:?}");
        #[cfg(not(test))]
        crate::terrain::ground::project(map, point)
    }
    fn level_ground(&mut self, class: u64, map: u64, xy: [i32; 2], height: &mut f32) {
        #[cfg(not(test))]
        {
            use crate::units::uu::UuHost;
            let mesh = if map == 0 { crate::units::uu_host::Game.map() } else { map };
            crate::units::cls_level_host::ee_units_lv_level_ground(
                class,
                mesh,
                xy[0] as u32 as u64,
                xy[1] as u32 as u64,
                height,
            );
        }
        #[cfg(test)]
        panic!("unexpected leveling {class} {map} {xy:?} {height}")
    }
    /// The forced move used to redirect produced and released units.
    fn new_location(&mut self, [x, y, z]: [f32; 3]) -> u64 {
        crate::units::goal_calls::ee_units_goal_new_location(false, x, y, z, true, false, 0., false, 0)
    }

    /// Complex units use their model position, simple units the centre of the tile at its height.
    fn world_position(&mut self, unit: u64) -> [f32; 3] {
        crate::units::unit_geom::position_of_for(&crate::astar::world_view::RegisteredWorld, unit)
    }
    /// The physical model's translation, without a tile-centre fallback.
    fn physical_position(&mut self, unit: u64) -> [f32; 3] {
        let mut m = [[0.; 4]; 4];
        self.read_transform(unit, &mut m);
        [m[0][3], m[1][3], m[2][3]]
    }

    fn ground_type(&mut self, tile: u64) -> i32 {
        crate::units::rec::with_tile(tile, |t| t.terrain_type() as i32).unwrap_or_default()
    }
    fn on_map_edge(&mut self, [x, y]: [i32; 2]) -> bool {
        #[cfg(not(test))]
        {
            crate::units::host_fwd::is_edge_tile(x, y)
        }
        #[cfg(test)]
        panic!("unexpected edge read at {x},{y}")
    }
    fn unit_tile(&mut self, unit: u64) -> u64 {
        crate::units::rec::TileSource::Unit(unit).handle()
    }
    fn tile_coords(&mut self, unit: u64) -> [i32; 2] {
        crate::units::rec::with_unit(unit, |u| [u.rts.mTileX, u.rts.mTileY]).unwrap_or_default()
    }
    /// Resolve the table row and its construction inputs in one read, before any creation callback.
    fn class_by_type(&mut self, unit_type: u32) -> (u64, crate::units::uc_create::ClassProfile) {
        let profile = super::rec::ClassRef::at(unit_type as usize)
            .and_then(super::uc_create::ClassProfile::read)
            .unwrap_or_default();
        (profile.handle, profile)
    }
    fn class_of_unit(&mut self, unit: u64) -> u64 {
        crate::units::rec::unit_class_handle(unit)
    }
    fn passenger_count(&self, unit: u64) -> u32 {
        crate::units::rec::with_unit(unit, |u| u.complex.mCargo.len() as u32).unwrap_or_default()
    }
    fn ground_height(&self, tile: u64) -> f32 {
        crate::units::rec::with_tile(tile, |t| t.height()).unwrap_or_default()
    }
    fn unit_ground_height(&self, unit: u64) -> f32 {
        crate::units::unit_geom::with_unit(unit, |u| u.tile().map_or(0., |t| t.height())).unwrap_or_default()
    }
    fn set_land_planet(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            crate::units::uu_cloak::game::set_land_planet(unit);
        }
        #[cfg(test)]
        panic!("unexpected planet assignment for unit {unit}");
    }
    fn tile_at(&mut self, xy: [i32; 2]) -> u64 {
        #[cfg(not(test))]
        {
            use crate::units::{uu::UuHost, uu_host::Game};
            let map = Game.map();
            Game.map_tile(map, xy[0], xy[1])
        }
        #[cfg(test)]
        panic!("unexpected tile read at {xy:?}");
    }

    /// Set the complex unit's transformation, updating tile membership.
    fn apply_transform(&mut self, unit: u64, m: &[[f32; 4]; 4]) {
        #[cfg(not(test))]
        crate::units::u12a_small::game::set_transformation_of(unit, m, true);
        #[cfg(test)]
        panic!("unexpected transformation of unit {unit}: {m:?}");
    }
    fn read_transform(&mut self, unit: u64, out: &mut [[f32; 4]; 4]) {
        if let Some(matrix) = crate::units::rec::with_unit(unit, |u| u.physical_model.location.m) {
            *out = matrix;
        }
    }
    fn queued_goal_at(&mut self, unit: u64, queue: usize, index: usize) -> Option<u64> {
        crate::units::goals::with_queue(unit, queue, |q| q.goal(index)).flatten()
    }
    fn first_queued_goal(&mut self, unit: u64, queue: usize) -> u64 {
        crate::units::goals::queued_goal(unit, queue)
    }
    fn read_goal_location(&mut self, goal: u64, point: &mut [f32; 3]) {
        crate::units::goal_calls::ee_units_goal_point(
            crate::units::rust_goal::GoalAction::Location,
            goal,
            0,
            point,
            true,
        );
    }
    fn attack_unit_target(&mut self, goal: u64) -> u64 {
        if self.goal_type(goal) == crate::unit_ids::EEUnitGoalKind::kGoalAttackUnit as u8 {
            crate::combat::goal_attack::attack_of(goal).target
        } else {
            0
        }
    }

    fn ground_location(&mut self, class: u64, at: &mut [f32; 3]) {
        #[cfg(not(test))]
        crate::units::uck_dispatch::game::ground_location(class, at);
        #[cfg(test)]
        panic!("unexpected ground projection on {class}: {at:?}");
    }
    fn new_location_2d(&mut self, [x, y]: [f32; 2]) -> u64 {
        self.new_location([x, y, 0.0])
    }
    fn next_part(&mut self, unit: u64) -> u64 {
        crate::world::RecordRead::scope(|t| crate::units::rec::unit_view(t, unit).map_or(0, |u| u.next_part_handle()))
    }
    fn previous_part(&mut self, unit: u64) -> u64 {
        crate::world::RecordRead::scope(|t| {
            crate::units::rec::unit_view(t, unit).map_or(0, |u| u.previous_part_handle())
        })
    }
    fn unit_command(&mut self, unit: u64) -> u32 {
        crate::world::RecordRead::scope(|t| crate::units::rec::unit_view(t, unit).map_or(0, |u| u.command_type()))
    }
    /// Resolve the staged player too. Its gameplay ID can differ from the table slot.
    fn spawn_owner(&mut self, unit: u64) -> Option<u32> {
        crate::world::RecordRead::scope(|t| Some(crate::units::rec::unit_view(t, unit)?.player()?.id()))
    }
    fn unit_player_id(&mut self, unit: u64) -> u32 {
        self.spawn_owner(unit).unwrap_or_default()
    }
    fn stop_unit_effect(&mut self, unit: u64) {
        #[cfg(not(test))]
        crate::units::cu_misc::play_effect(&mut crate::units::cu_body::game::Game::default(), unit, 100000);
        #[cfg(test)]
        panic!("unexpected effect stop on unit {unit}");
    }
    fn start_unit_action(&mut self, unit: u64, action: u32) {
        #[cfg(not(test))]
        crate::units::cu_body::start_action(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            i64::from(action as i32),
        );
        #[cfg(test)]
        panic!("unexpected action {action} for unit {unit}");
    }
    /// Initiating class is explicit at creation, even when the unit record differs.
    fn class_action_changed(&mut self, class: u64, unit: u64) {
        #[cfg(not(test))]
        crate::units::uck_kinds::game::action_changed(class, unit);
        #[cfg(test)]
        panic!("unexpected action change for class {class} unit {unit}");
    }
    fn unit_action_changed(&mut self, unit: u64) {
        let class = crate::units::rec::unit_class_handle(unit);
        if class != 0 {
            self.class_action_changed(class, unit);
        }
    }
    fn human_owner(&mut self, unit: u64) -> bool {
        super::unit_queries::UnitQueries { unit, class: 0 }
            .inspect_target(|target| target.owner().is_some_and(crate::world::Player::is_human))
    }
    fn unit_type_id(&mut self, unit: u64) -> u32 {
        crate::units::rec::with_unit_class(unit, |_, c| c.fields.mUnitType).unwrap_or_default()
    }
    fn paratrooper_bomber(&mut self, unit: u64) -> bool {
        crate::units::rec::with_unit_class(unit, |_, c| c.fields.mIsParatrooperBomber).unwrap_or_default()
    }
    fn population_limit(&mut self, unit: u64) -> i32 {
        #[cfg(test)]
        panic!("unexpected population limit for {unit}");
        #[cfg(not(test))]
        {
            let player = (super::unit_queries::UnitQueries { unit, class: 0 })
                .inspect_link(|world, u| crate::units::rec::player_handle_in(world, u.and_then(|u| u.rts.mPlayer)));
            crate::units::player::refs_of(player).map_or(0, |refs| refs.population_limit(0))
        }
    }
    fn cargo_room(&mut self, unit: u64) -> i32 {
        crate::units::rec::with_unit(unit, |u| u.complex.mCargoRoom).unwrap_or_default()
    }
    fn goal_suits(&mut self, goal: u64, unit: u64) -> bool {
        crate::units::goal_obj::invoke(goal, crate::units::rust_goal::GoalAction::Suits, (unit, 0)) != 0
    }
    fn clone_goal(&mut self, goal: u64) -> u64 {
        crate::units::goal_obj::clone_unit_order(goal)
    }
    fn queue_goal(&mut self, unit: u64, goal: u64) {
        #[cfg(test)]
        panic!("unexpected queue of goal {goal} for unit {unit}");
        #[cfg(not(test))]
        crate::units::goals::ee_units_unit_queue_goal(unit, goal, 0);
    }
    fn clear_goal_queue(&mut self, unit: u64) {
        #[cfg(not(test))]
        crate::units::cu_misc::clear_goal_queue(&mut crate::units::cu_body::game::Game::default(), unit, 0);
        #[cfg(test)]
        panic!("unexpected goal clear for unit {unit}");
    }
    fn complex_handle(&mut self, unit: u64) -> u64 {
        crate::units::rec::complex_handle(unit)
    }
    fn current_goal(&mut self, unit: u64) -> u64 {
        crate::units::rec::with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw))
            .unwrap_or_default()
    }
    fn goal_type(&mut self, goal: u64) -> u8 {
        crate::units::goal_obj::goal_kind_at(goal as usize)
    }
    #[cfg(test)]
    fn cinematic(&self) -> bool {
        crate::scenario::world_views::in_cinematic()
    }
    fn has_tile_node(&self, unit: u64) -> bool {
        crate::units::rec::with_unit(unit, |u| u.rts.mTileNode.is_some()).unwrap_or(false)
    }
    fn seen_by_current(&mut self, unit: u64) -> bool {
        #[cfg(not(test))]
        {
            crate::combat::cg_query::seen_by_current(unit)
        }
        #[cfg(test)]
        panic!("unexpected visibility query on unit {unit}");
    }
    fn living(&mut self, unit: u64) -> bool {
        crate::units::rec::with_unit(unit, |u| u.unit.mHitPoints > 0).unwrap_or(false)
    }

    fn sound_schedule(&self, unit: u64) -> Option<(u32, u32, crate::units::audio::UnitAudio)> {
        let (audio, clock, id) = super::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|target| {
            let u = target.unit()?;
            let shared = &target.world.shared;
            let current = Some(u.complex.mSound?);
            let audio = crate::units::audio::UnitAudio { catalog: shared.sounds.clone(), current };
            Some((audio, shared.clock.clone(), u.rts.mUnitID))
        })?;
        if audio.voice()?.instance() == u32::MAX {
            return None;
        }
        Some((clock.snapshot().map_or(0, |p| p.mNumTicksDone), id, audio))
    }

    #[cfg(test)]
    fn production_time(&self, unit: u64) -> i32 {
        crate::units::rec::with_unit(unit, |u| u.complex.mProductionTime).unwrap_or_default()
    }

    #[cfg(test)]
    fn instant_build(&self, unit: u64) -> bool {
        super::unit_queries::UnitQueries { unit, class: 0 }
            .inspect_target(|target| target.owner().is_some_and(|p| p.fields.mInstantBuild))
    }

    fn play_animation(&mut self, unit: u64, animation: u32) {
        #[cfg(not(test))]
        crate::units::cu_body::set_animation(
            &mut crate::units::cu_body::game::Game::default(),
            unit,
            i64::from(animation as i32),
            -1,
            false,
        );
        #[cfg(test)]
        panic!("unexpected animation {animation} for unit {unit}");
    }
    fn sound_parameters(&mut self, UnitSound { class, unit, sound }: UnitSound) -> [f32; 3] {
        #[cfg(not(test))]
        {
            let mut params = [0.; 3];
            let [volume, pan, pitch] = &mut params;
            crate::units::uck_dispatch::game::sound_params(
                [class, unit, sound],
                &mut crate::units::uc_rest::SoundOuts { volume, pan, pitch },
            );
            params
        }
        #[cfg(test)]
        panic!("unexpected sound parameters for {class} {unit} {sound}");
    }

    fn model_sounds(&self, unit: u64, state: Option<usize>) -> [u64; 2] {
        #[cfg(not(test))]
        {
            let model = crate::units::host_fwd::unit_model_state(unit);
            model
                .assets
                .graphics
                .part(model.handle, state.unwrap_or(model.animation), crate::geom::graphic::Tags::Count)
                .sounds
        }
        #[cfg(test)]
        panic!("unexpected model sounds on {unit}: {state:?}");
    }
    fn unit_audio(&self, unit: u64) -> crate::units::audio::UnitAudio {
        #[cfg(not(test))]
        {
            use crate::units::cu_records::RecordQuery;
            crate::units::audio::PlaybackSource.live(unit)
        }
        #[cfg(test)]
        panic!("unexpected playback source for {unit}")
    }
    fn sample_id(&self, catalog: &crate::units::audio::Sounds, sound: u64) -> u32 {
        catalog.record(sound as usize).map_or(0, |r| r.snapshot().1)
    }
    fn playing_sample(&mut self, audio: &crate::units::audio::UnitAudio) -> u32 {
        audio.voice().map_or(u32::MAX, |n| n.sample())
    }
    fn adjust_sound(&mut self, unit: u64, params: [f32; 3]) {
        if let Some(n) = self.unit_audio(unit).voice() {
            n.parameters(params);
        }
    }
    fn stop_unit_sound(&mut self, unit: u64, audio: &crate::units::audio::UnitAudio) {
        if let Some(n) = audio.voice() {
            n.stop(!n.looping());
        }
        #[cfg(not(test))]
        crate::units::cu_small::release_sound(&mut crate::units::cu_body::game::Game::default(), unit);
        #[cfg(test)]
        panic!("unexpected sound stop on {unit}");
    }
    fn play_animation_sound(&mut self, unit: u64, sound: u64, params: [f32; 3], catalog: &crate::units::audio::Sounds) {
        #[cfg(not(test))]
        {
            // SetSound retains its own reference before we release the temporary one.
            let id = catalog.referenced(sound as usize, params);
            crate::units::cu_small::set_sound(
                &mut crate::units::cu_body::game::Game::default(),
                unit,
                crate::ids::SoundInstanceHandle::opt_u64(id),
            );
            if let Some(id) = id {
                catalog.release(id);
            }
        }
        #[cfg(test)]
        {
            let _ = catalog;
            panic!("unexpected playback on {unit}: {sound} {params:?}");
        }
    }
    fn sound_in_view(&mut self, unit: u64) -> bool {
        // Query after the tick filters. Do not hold the unit arena while taking camera or model locks.
        use crate::geom::visibility::{frame_visible, volumes_visible};
        let (location, scale, model, frame, built, shared) =
            crate::units::rec::with_unit_and_class(unit, |world, u, _| {
                let m = &u.physical_model;
                (m.location, m.scale, m.model, m.frame, m.built_volumes, world.shared.clone())
            })
            .expect("live sound unit");
        let (viewport, ortho) = shared.camera.projection();
        match built {
            Some(volumes) => volumes_visible(&location, scale, &volumes, &viewport, ortho),
            None => model
                .and_then(|id| shared.models.info(id))
                .is_some_and(|info| frame_visible(&location, scale, &info, frame, &viewport, ortho)),
        }
    }
    fn drop_unit_path(&mut self, unit: u64) {
        #[cfg(not(test))]
        crate::units::waypoints::ee_units_waypoints_drop(unit);
        #[cfg(test)]
        panic!("unexpected path drop on unit {unit}");
    }
    fn heal_target(&self, goal: u64) -> u64 {
        crate::combat::goal_heal::ee_combat_heal_target(goal)
    }
    fn can_reach_patient(&self, unit: u64, target: u64) -> bool {
        #[cfg(not(test))]
        {
            crate::combat::cg_query::cgq_heal_in_range(unit, target)
        }
        #[cfg(test)]
        panic!("unexpected range query on {unit} for {target}");
    }
    fn healing_graphic(&self, unit: u64) -> Option<(Provider, u64, u32)> {
        let (graphic, effects, provider) = crate::units::rec::with_unit_and_class(unit, |world, _, class| {
            let graphic = class?.links.mHealEffect.raw() as u64;
            (graphic != 0).then(|| (graphic, world.shared.graphic_effects.clone(), world.shared.effects))
        })??;
        let fields = effects.active_fields(graphic).unwrap_or_default();
        Some((provider, graphic, fields.mKind as u32))
    }
    fn create_effect_at(&mut self, provider: Provider, request: EffectRequest<'static>) -> EffectCreated {
        provider.create(&request)
    }
    fn active_heal_effect(&self, unit: u64) -> EffectHandle {
        crate::units::rec::with_unit(unit, |u| EffectHandle(u.complex.mHealEffect.mValue)).unwrap_or_default()
    }
    fn set_unit_hit_points(&mut self, unit: u64, hit_points: i32) {
        #[cfg(not(test))]
        crate::units::eu_body::game::set_hit_points(unit, i64::from(hit_points));
        #[cfg(test)]
        panic!("unexpected hit point update on {unit}: {hit_points}");
    }

    /// Hit point changes can affect the active group, so resolve it after the setter.
    fn refresh_active_group(&mut self, unit: u64) {
        #[cfg(not(test))]
        {
            if let Some(owner) = crate::units::player_units::UnitQuery::Unit(unit).selected_panel_owner() {
                owner.ui.reset_panel();
            }
        }
        #[cfg(test)]
        panic!("unexpected panel check on {unit}");
    }

    fn regeneration_input(
        &mut self,
        unit: u64,
        garrison: bool,
    ) -> Option<(crate::combat::EeCombatRegenerateIn, FormulaTrace)> {
        #[cfg(not(test))]
        {
            let (mut input, trace) = crate::units::step::UnitStep::live(unit, |step| {
                let world = crate::world::WorldView::from_world(step.world);
                if world.as_ref().is_some_and(|v| v.in_cinematic()) {
                    return None;
                }
                let tick_ms = world.map(|v| v.tick_ms() as i32);
                let trace = FormulaTrace::for_session(&step.world.shared);
                step.regeneration(garrison, tick_ms).map(|i| (i, trace))
            })?;
            input.interval = crate::tech::civ::rules().combat.regeneration_interval;
            Some((input, trace))
        }
        #[cfg(test)]
        panic!("unexpected regeneration of {unit}, garrison={garrison}")
    }

    /// Skip empty slots together, returning one capture before any hit-point update.
    fn healing_input(&mut self, scan: &mut GarrisonScan) -> Option<(u64, crate::combat::EeCombatHealIn)> {
        crate::units::player_units::UnitQuery::Unit(scan.carrier)
            .read(|world, unit| scan.next_in(world, unit))
            .flatten()
    }

    /// Read one animation state from the current graphic, including both sound cues.
    fn animation_model(&mut self, unit: u64, input: &mut crate::units::animate::EeUnitsAnimateIn) {
        crate::units::uc_anim::animation_model(unit, crate::units::uc_anim::FrameSet::Current, input);
    }
    /// A creation callback may have changed the class. Resolve its link and
    /// the renderer belonging to that class in the same post-callback read.
    fn attachment_profile(&mut self, class: u64) -> (Provider, crate::units::uc_create::ClassProfile) {
        #[cfg(not(test))]
        {
            use crate::units::uc_create::ClassProfile;
            crate::units::unit_queries::UnitQueries { class, unit: 0 }.inspect_target(|target| {
                let profile = target
                    .dispatch()
                    .map(|ctx| ClassProfile::from_class(ctx.class, ctx.world.unit_classes()))
                    .unwrap_or_default();
                (target.world.shared.effects, profile)
            })
        }
        #[cfg(test)]
        {
            (Provider::default(), self.class_profile(class))
        }
    }
    fn attach_effect(&mut self, unit: u64, provider: Provider, effect: u64, keep: bool) {
        #[cfg(not(test))]
        crate::units::host_fwd::create_unit_effect(provider, unit, effect, keep);
        #[cfg(test)]
        panic!("unexpected attachment {effect} on {unit} (keep={keep}, provider={provider:?})");
    }

    fn class_profile(&mut self, class: u64) -> crate::units::uc_create::ClassProfile {
        crate::units::uc_create::ClassProfile::read(class).unwrap_or_default()
    }

    fn terrain_tilt(
        &mut self,
        map: u64,
        location: &ee_base::math::types::GeTransformation,
        axis: crate::terrain::ground::SlopeAxis,
    ) -> f32 {
        crate::terrain::ground::terrain_tilt(crate::units::rec::MapSource::Installed(map), location, axis)
    }

    fn edit_unit(&mut self, unit: u64, edit: UnitEdit);

    /// Owned unit list for building and gate queries.
    fn snapshot_units(&mut self, _tile: u64) -> Vec<u64> {
        Vec::new()
    }

    /// Record a formula while inputs and outputs are borrowed from the caller.
    fn capture_formula(&mut self, trace: FormulaTrace, record: crate::combat::captured::UnitCapture<'_>) {
        record.commit(trace);
    }
}

/// `Heal(unit)`: the healer's path dropped; in range of its heal goal's target, the heal animation and the class's
/// heal effect (between the two or on the target, by the effect's kind), kept as the unit's heal effect.
pub fn heal<H: UcHost + ?Sized>(h: &mut H, _class: u64, unit: u64) {
    let goal = h.current_goal(unit);
    let healing = goal != 0 && h.goal_type(goal) == crate::unit_ids::EEUnitGoalKind::kGoalHealUnit as u8;
    h.drop_unit_path(unit);
    if !healing || !h.can_reach_patient(unit, h.heal_target(goal)) {
        return;
    }
    h.play_animation(unit, 3);
    let Some((provider, graphic_effect, kind)) = h.healing_graphic(unit) else { return };
    // Starting the animation can re-enter the simulation. Resolve the target again.
    let place = if HEAL_BETWEEN_KINDS.contains(&kind) {
        Some(EffectPlace::BetweenUnits { from: unit, to: h.heal_target(goal) })
    } else if HEAL_ON_TARGET_KINDS.contains(&kind) {
        Some(EffectPlace::Unit { unit: h.heal_target(goal), keeps_unit: false, tag_point: 0, goal_index: 0 })
    } else {
        None
    };
    let handle = if let Some(place) = place {
        let created = h.create_effect_at(provider, EffectRequest { graphic_effect, place });
        if created.result != 0 {
            return;
        }
        created.handle
    } else {
        EffectHandle::NONE
    };
    if h.active_heal_effect(unit) != handle {
        h.edit_unit(unit, UnitEdit::HealEffect(handle.0));
    }
}

/// `UpdateBuilding(unit)` (EEUCBuilding::Update): production counted down (a finished unit produced, a finished
/// technology researched), the orbitals, camouflage, effects, the rotting parts, the production queue and the
/// garrison's healing.
pub fn update_building<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let production = h.production_tick(unit);
    if production == ProductionTick::Disabled {
        return;
    }
    if let ProductionTick::Advance { time, tick, instant } = production {
        let step = if tick == 0 { 1 } else { tick };
        let mut left = time.wrapping_sub(step);
        if instant && left >= 0 {
            left = -1;
        }
        if left <= 0 {
            left = 0;
            if let Some(made) = h.complete_research(unit) {
                if !h.is_land_building(made) && !h.finish_production(class, unit, made) {
                    left = 5000;
                }
            } else {
                h.stop_unit_effect(unit);
            }
        }
        h.edit_unit(unit, UnitEdit::ProductionTime(left));
    }
    h.advance_orbitals(unit);
    h.advance_camouflage(class, unit);
    h.advance_effects(class, unit);
    if h.unit_command(unit) == ACTION_UNIT_ROTTING {
        let time = h.advance_rot(unit);
        let mut linked = h.next_part(unit);
        while linked != 0 {
            h.edit_unit(linked, UnitEdit::RottingTime(time));
            linked = h.next_part(linked);
        }
    }
    h.continue_production(unit);
    crate::units::uc_anim::heal_garrison(h, class, unit);
}

/// `UpdateAnimal(unit)`: physics, effects, timers and animation; fires on attack frames and lets its carcass rot.
pub fn update_animal<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let (frame, physics) = UnitTick::remember(h, class, unit);
    if physics {
        h.step_physics(class, unit);
    }
    h.advance_effects(class, unit);
    h.advance_combat_timers(unit);
    let result = crate::units::uc_anim::animate(h, class, unit);
    refresh_sound(h, class, unit);
    match h.unit_command(unit) {
        ACTION_ATTACK_ENEMY_UNIT | ACTION_ATTACK_LOCATION | ACTION_WAIT_FOR_RELOAD => {
            crate::units::uc_anim::fire_on_attack_frame(h, class, unit, result, frame);
        }
        ACTION_RESOURCES_ROTTING => {
            h.decay_resources(unit);
        }
        ACTION_UNIT_ROTTING => {
            h.advance_rot(unit);
        }
        _ => {}
    }
}

/// `RefreshSound(unit)`: the volume, pan and pitch of the unit's animation sound every third tick (off-screen every
/// 21st), when the sound playing is its animation's.
pub fn refresh_sound<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let Some((tick, id, audio)) = h.sound_schedule(unit) else {
        return;
    };
    if id % 3 != tick % 3 || (id % 21 != tick % 21 && !h.sound_in_view(unit)) {
        return;
    }
    let sample = h.playing_sample(&audio);
    if let Some(sound) =
        h.model_sounds(unit, None).into_iter().find(|&s| s != 0 && h.sample_id(&audio.catalog, s) == sample)
    {
        let params = h.sound_parameters(UnitSound { class, unit, sound });
        h.adjust_sound(unit, params);
    }
}

/// `CreateDeathUnit(unit)`: the class's death unit spawned on the unit's (or its container's) tile, launched at
/// that point (a ground attack from there, owned by the dying unit), with the muzzle flash.
#[allow(clippy::neg_cmp_op_on_partial_ord)] // the original's `!(z > 0)`: a NaN height is raised too
pub fn create_death_unit<H: UcHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let Some(DeathSpawn { class: spawn, owner, position: mut point, tile }) = h.death_spawn(class, unit) else {
        return;
    };
    if !(point[2] > 0.0) {
        point[2] = 0.3;
    }
    let created = if let Some(id) = owner {
        let new_unit = h.spawn_on_tile(spawn, None, tile, id as i32);
        h.complex_handle(new_unit)
    } else {
        0
    };
    let goal = h.ground_attack(point);
    h.edit_unit(created, UnitEdit::Velocity(0.));
    h.edit_unit(created, UnitEdit::OwnLauncher);
    h.set_projectile_owner(created, unit);
    h.edit_unit(created, UnitEdit::ProjectileStart(point));
    h.assign_unit_goal(created, goal);
    h.start_unit_action(created, ACTION_ADVANCE);
    h.unit_action_changed(created);
    if let Some((provider, flash)) = h.muzzle_flash(created) {
        let [x, y, z] = point;
        let at = ee_base::math::types::Ge3DPoint { x, y, z };
        h.create_effect_at(provider, EffectRequest { graphic_effect: flash, place: EffectPlace::Placed { at } });
    }
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;

    #[derive(Default)]
    pub(crate) struct Game {
        pub(crate) records: crate::units::eu_more::Game,
        pub(crate) capture: crate::combat::cg_query::CaptureScope,
        pub(crate) tags: Vec<crate::geom::graphic::Tag>,
    }

    impl UcHost for Game {
        fn created(&mut self, class: u64, event: crate::units::uc_create::CreationEvent) {
            event.apply(&mut self.records, class);
        }

        fn advance_trail(&mut self, unit: u64) -> bool {
            use crate::units::eu_more::UnitRecords;
            self.records.records(|world| {
                let Some(id) = world.units().id_of_handle(unit) else { return false };
                let time = world.units().get(id).unwrap().complex.mTrailEffectTimer;
                if time <= 0 {
                    return false;
                }
                let step = world.shared.clock.snapshot().map_or(0, |p| p.mTickTimeMs);
                world.units_mut().get_mut(id).unwrap().complex.mTrailEffectTimer = trail_remaining(time, step);
                true
            })
        }

        fn edit_unit(&mut self, unit: u64, edit: UnitEdit) {
            EditTarget::Direct(unit).edit(&mut self.records, edit);
        }

        fn advancing_attack_frame(&mut self, unit: u64, index: u32, advanced: bool) -> Option<u32> {
            let (frame, state, paused) = crate::units::rec::with_unit(unit, |u| {
                (u.physical_model.frame, u.complex.mAnimation, u.complex.mIsAnimationPaused)
            })
            .unwrap_or_default();
            (state == index && advanced && !paused).then_some(frame)
        }
        fn ripple_points(&mut self, unit: u64) -> usize {
            let model = crate::units::host_fwd::unit_model_state(unit);
            let part = model.assets.graphics.part(
                model.handle,
                model.animation as u8 as usize,
                crate::geom::graphic::Tags::Kind(0x22),
            );
            self.tags = part.points;
            part.tag_count.map_or(0, |_| self.tags.len())
        }
        fn ripple_offset(&mut self, unit: u64, index: usize) -> ee_base::math::types::Ge3DPoint {
            crate::units::uc_create::UcCreateRust::tag_chain(self, unit, index)
                .map(|point| point.offset())
                .unwrap_or_default()
        }
        fn armed_tick(&mut self, class: u64, unit: u64) -> Option<(UnitTick, bool)> {
            crate::units::player_units::UnitQuery::Unit(unit)
                .read(|world, handle| {
                    let t = UnitTick::read(world.units().get_by_handle(handle)?);
                    Some((t, t.physics(world, class)))
                })
                .flatten()
        }
        fn production_tick(&mut self, unit: u64) -> ProductionTick {
            crate::units::player_units::UnitQuery::Unit(unit)
                .read(|world, handle| world.units().get_by_handle(handle).map(|u| ProductionTick::read(world, u)))
                .flatten()
                .unwrap_or(ProductionTick::Idle)
        }
        fn remember_tick(&mut self, class: u64, unit: u64) -> Option<(u32, bool)> {
            crate::units::step::UnitStep::live(unit, |step| step.remember_frame(class))
        }

        fn snapshot_units(&mut self, tile: u64) -> Vec<u64> {
            crate::units::host_fwd::with_tile(tile, crate::world::Tile::unit_snapshot).unwrap_or_default()
        }
    }
}

#[cfg(test)]
#[path = "uc_body_tests.rs"]
mod tests;
