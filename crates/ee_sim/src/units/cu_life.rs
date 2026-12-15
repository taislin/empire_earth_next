//! `EEComplexUnit`'s life-cycle bodies over its C++ members (the units' lane, round 7; were EEComplexUnit.cpp):
//! `CopyFrom`, `ResetEEComplexUnit`, `Init`, `FreeNode`, `SwapGraphic`, `ClearGoals`, `StepAside`, `IsNextToTile`,
//! `UpdateFanaticismColor`, `GetChecksum`. The host operations keep the original callback order.
//! Consecutive record writes share a borrow between callbacks. The choices, loops and arithmetic
//! are here.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::ids::BehaviorId;
use crate::units::cu_body::*;
use crate::units::cu_records::{Change, ClassField, Field, FloatField, Query};
use crate::units::unit_bulk::{EeUnitsComplexCopyIn, EeUnitsComplexResetIn};
use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsOrbital, EeUnitsWheel};

// ResetEEComplexUnit's consecutive field writes, separated by host callbacks.

// FreeNode's

// ClearGoals'

// SwapGraphic's (`a` the old graphic, `b` the new one's handle where noted)

// StepAside's

// IsNextToTile's

// UpdateFanaticismColor's

// GetChecksum's

// Init's

/// The four maxima used to scale the replacement unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UpgradeLimits {
    pub hit_points: i32,
    pub power: i32,
    pub flight_time: i32,
    pub reload_time: i32,
}

/// Each step copies consecutive fields between two callbacks. A callback
/// may replace either unit, so the host resolves both handles afresh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CopyStep {
    ProjectileStart,
    State { same_size: bool },
    Height,
    Angles { turrets: usize },
    Scaled { src_upgrade: u64, dst_upgrade: u64, copy_cloakable: bool },
    Movement,
    WaypointsAndBuildQueue,
    Production,
    Container,
}

impl CopyStep {
    pub(super) fn apply_in(self, world: &mut crate::World, handles: [u64; 2]) {
        let limits = self.limits(|handle| {
            world
                .upgrade(handle)
                .map(|u| UpgradeLimits {
                    hit_points: u.fields.mMaxHitPoints,
                    power: u.fields.mPower,
                    flight_time: u.fields.mFlightTime,
                    reload_time: u.fields.mReloadTime,
                })
                .unwrap_or_default()
        });
        if let Some((dst, src)) = world.units_mut().get2_by_handle_mut(handles) {
            // A missing source path leaves the destination path intact. The
            // build queue is replaced unconditionally, even for an empty source.
            if self == Self::WaypointsAndBuildQueue {
                if let Some(path) = &src.waypoints {
                    dst.waypoints = Some(path.clone());
                }
            }
            self.apply(&mut dst.complex, &src.complex, limits);
        }
    }

    fn limits(self, get: impl Fn(u64) -> UpgradeLimits) -> [UpgradeLimits; 2] {
        match self {
            Self::Scaled { src_upgrade, dst_upgrade, .. } => [get(src_upgrade), get(dst_upgrade)],
            _ => Default::default(),
        }
    }

    fn apply(
        self,
        dst: &mut EeUnitsComplexUnitFields,
        src: &EeUnitsComplexUnitFields,
        [source, target]: [UpgradeLimits; 2],
    ) {
        match self {
            Self::ProjectileStart => dst.mProjectileStart = src.mProjectileStart,
            Self::State { same_size } => copy_state(dst, src, same_size),
            Self::Height => dst.mHeight = src.mHeight,
            Self::Angles { turrets } => copy_part_angles(dst, src, turrets),
            Self::Scaled { copy_cloakable, .. } => crate::units::unit_bulk::copy_first(
                dst,
                src,
                &EeUnitsComplexCopyIn {
                    other_max_hit_points: source.hit_points,
                    max_hit_points: target.hit_points,
                    other_power: source.power,
                    power: target.power,
                    other_flight_time: source.flight_time,
                    flight_time: target.flight_time,
                    other_reload_time: source.reload_time,
                    reload_time: target.reload_time,
                    copy_cloakable,
                },
            ),
            Self::Movement => {
                dst.mLastMapPosition = src.mLastMapPosition;
                dst.mU0DC = src.mU0DC;
                dst.mCommand = src.mCommand;
                crate::units::unit_bulk::copy_second(dst, src);
            }
            Self::WaypointsAndBuildQueue => dst.mBuildQueue.clone_from(&src.mBuildQueue),
            Self::Production => {
                crate::units::unit_bulk::copy_third(dst, src);
                dst.mHomeBase = src.mHomeBase;
            }
            Self::Container => dst.mContainer = src.mContainer,
        }
    }
}

fn copy_state(dst: &mut EeUnitsComplexUnitFields, src: &EeUnitsComplexUnitFields, same_size: bool) {
    if same_size {
        dst.mAngularVelocity = src.mAngularVelocity;
        dst.mOrientation = src.mOrientation;
    }
    dst.mInitialContactLocation = src.mInitialContactLocation;
    dst.mInitialContactHeading = src.mInitialContactHeading;
    dst.mUnitVariables.clone_from(&src.mUnitVariables);
    dst.mBehavior = src.mBehavior;
}

/// Plain writes in the gaps between calls that can re-enter the unit host.
/// Each phase gets one borrow of the record and leaves later phases untouched.
pub(crate) fn reset_collections(cx: &mut EeUnitsComplexUnitFields) {
    cx.mBuildQueue.clear();
    cx.mCitizenBuildQueue.clear();
    cx.mBoundedPathTiles.clear();
    cx.mCargo.clear();
}

pub(crate) fn reset_map_state(cx: &mut EeUnitsComplexUnitFields) {
    cx.mUnitVariables.clear();
    cx.mUnitVariables.resize(3, 0);
    cx.mLastMapPosition = Default::default();
    cx.mU0DC.x = -10000.0;
    cx.mU0DC.y = -10000.0;
}

pub(crate) fn reset_links(cx: &mut EeUnitsComplexUnitFields) {
    cx.mLauncherClass = None;
    cx.mOwner = None;
    cx.mActiveGroup = None;
    cx.mPreviousPart = None;
    cx.mNextPart = None;
    cx.mHomeBase = None;
    cx.mContainer = None;
    cx.mSound = None;
    cx.mCollisionTile.mX = -10000;
    cx.mCollisionTile.mY = -10000;
    cx.mProjectileStart = Default::default();
    cx.mActiveGoal = None;
    cx.mGoalState = None;
    cx.mConversionEffect.mValue = u32::MAX;
    cx.mHealEffect.mValue = u32::MAX;
    cx.mBlockingUnit = None;
    cx.mPatrolGroup = None;
    cx.mTurretAngles.clear();
    cx.mOrbitals.clear();
    cx.mWheels.clear();
    cx.mGatheredResource = None;
    cx.mLastResource = None;
    cx.mCommand = None;
    cx.mLastAttacker = None;
}

pub(crate) fn reset_appearance(cx: &mut EeUnitsComplexUnitFields) {
    cx.mAngularVelocity = Default::default();
    cx.mOrientation = cx.mAngularVelocity;
    cx.mColor = ee_base::math::types::GeColor { red: 1.0, green: 1.0, blue: 1.0 };
    cx.mMine = None;
}

pub(crate) fn reset_after_release(cx: &mut EeUnitsComplexUnitFields) {
    cx.mHerd = None;
    cx.mHolder = None;
    cx.mFireEffect.mValue = 0;
}

/// `kGoalUnloadTransport`
const GOAL_UNLOAD_TRANSPORT: u8 = 8;
const BEHAVIOR_HARASS: BehaviorId = BehaviorId::new(3);
const BEHAVIOR_CAUTIOUS: BehaviorId = BehaviorId::new(4);
const BEHAVIOR_DEFAULT: BehaviorId = BehaviorId::new(5);
/// `kActionIdle`, `kActionWaitForOpenPosition`, `kActionGatherResource`, `kActionMoveToWaitingArea`,
/// `kActionPrepareToMove`
const ACTION_IDLE: i64 = 5000;
const ACTION_WAIT_FOR_OPEN_POSITION: i64 = 4026;
const ACTION_GATHER_RESOURCE: i64 = 4004;
const ACTION_MOVE_TO_WAITING_AREA: i64 = 4023;
const ACTION_PREPARE_TO_MOVE: i64 = 8000;
/// `kUnitFamilyAnimal`
const FAMILY_ANIMAL: i64 = 0x11;
/// `kUnitCategoryLandCitizen`, `kUnitCategoryNavalCitizen`
const CATEGORY_LAND_CITIZEN: i64 = 6;
const CATEGORY_NAVAL_CITIZEN: i64 = 0x16;
/// a full turn (the reset's heading)
const TWO_PI: f32 = 6.283_185_5;

struct S<'h, H: CuHost + ?Sized> {
    h: &'h mut H,
    unit: u64,
}

#[cfg(test)]
fn bits(v: f32) -> i64 {
    i64::from(v.to_bits())
}

/// The receiving player and whether the source and destination have
/// different owners at the moment movement was copied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PassengerTransfer {
    pub player: u64,
    pub conversion: bool,
}

impl super::step::UnitStep<'_> {
    /// Check the live object kinds and copy the first field before the animation
    /// callbacks. A simple source still reaches the base copy via its RTS handle.
    pub(super) fn begin_copy(self, source: u64) -> Option<u64> {
        use crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        let dst = self.world.units().get(self.key?)?;
        if dst.rts.mObjectKind.mValue != EE_OBJECT_COMPLEX_UNIT {
            return None;
        }
        if !super::rec::unit_in(self.world, source)
            .is_some_and(|src| src.rts.mObjectKind.mValue == EE_OBJECT_COMPLEX_UNIT)
        {
            return Some(0);
        }
        if source != self.handle {
            CopyStep::ProjectileStart.apply_in(self.world, [self.handle, source]);
        }
        Some(source)
    }

    pub(super) fn copy_movement(self, other: u64) -> PassengerTransfer {
        if self.handle != other && other != 0 && self.key.is_some() {
            CopyStep::Movement.apply_in(self.world, [self.handle, other]);
        }
        let units = self.world.units();
        let dst = self.key.and_then(|id| units.get(id)).map(|u| u.rts.mPlayer);
        let src = units.get_by_handle(other).map(|u| u.rts.mPlayer);
        // A missing record is distinct from an existing unit without a player.
        PassengerTransfer { player: super::rec::player_handle_in(self.world, dst.flatten()), conversion: dst != src }
    }
}

/// A copy can replace links and reenter the simulation through media,
/// owner, effect or reference callbacks. Each local part works against
/// the source and destination resolved in the same borrowed world.
struct CopyPair<'a> {
    destination: super::step::UnitStep<'a>,
    source: u64,
}

impl CopyPair<'_> {
    fn read(&self, query: Query) -> i64 {
        query.get(self.destination.world, self.destination.handle)
    }
    fn source(&self, query: Query) -> i64 {
        query.get(self.destination.world, self.source)
    }
    fn transform(&mut self) {
        crate::units::uc_body::UnitEdit::CopyTransform(self.source)
            .apply_in(self.destination.world, self.destination.handle);
    }
    fn restore_behavior(&mut self) {
        self.destination.change(Change::RestoreBehavior);
    }
    fn copy(&mut self, step: CopyStep) {
        let dst = &mut self.destination;
        if dst.key.is_some() && dst.handle != self.source && self.source != 0 {
            step.apply_in(dst.world, [dst.handle, self.source]);
        }
    }
    fn upgrades(&self) -> [u64; 2] {
        [self.destination.handle, self.source]
            .map(|handle| super::player_upgrades::class_upgrade_in(self.destination.world, handle, 0).unwrap_or(0))
    }

    /// Check both ends each time, since clearing or cloning a goal may resize the queues.
    fn shared_queue(&self, queue: usize) -> bool {
        let dst = &self.destination;
        let units = dst.world.units();
        units.get_by_handle(self.source).is_some_and(|u| queue < u.goal_queues().len())
            && dst.key.and_then(|id| units.get(id)).is_some_and(|u| queue < u.goal_queues().len())
    }

    fn goal(&self, queue: usize, index: usize) -> Option<(u64, bool)> {
        let world = &*self.destination.world;
        let goal = world.units().get_by_handle(self.source)?.owned_goal_queue(queue)?.goal(index)?;
        let unload = super::goal_obj::goal_kind_at_in(world, goal as usize) == GOAL_UNLOAD_TRANSPORT
            && self.read(Query::SamePlayer(self.source)) != 0;
        Some((goal, unload))
    }

    /// The base is retained before copying the container, even when they
    /// point to the same unit. Never dereference a recycled arena slot.
    fn retain(&mut self, link: Query) -> u64 {
        let handle = self.read(link) as u64;
        let units = self.destination.world.units_mut();
        if let Some(id) = units.id_of_handle(handle) {
            units.add_holder(id);
        }
        handle
    }
}

#[cfg(not(test))]
fn copy_records<H: CuHost + ?Sized, R>(
    _: &mut H,
    [unit, source]: [u64; 2],
    edit: impl FnOnce(&mut CopyPair<'_>) -> R,
) -> R {
    super::step::UnitStep::live(unit, |destination| edit(&mut CopyPair { destination, source }))
}

/// Preserve the individual statements in the test recorder.
#[cfg(test)]
struct RecordedPair<'a, H: ?Sized> {
    host: &'a mut H,
    pair: [u64; 2],
}
#[cfg(test)]
impl<H: CuHost + ?Sized> RecordedPair<'_, H> {
    fn read(&mut self, query: Query) -> i64 {
        self.host.read_record(self.pair[0], query)
    }
    fn source(&mut self, query: Query) -> i64 {
        self.host.read_peer(self.pair[0], self.pair[1], query)
    }
    fn transform(&mut self) {
        self.host.edit_unit(self.pair[0], crate::units::uc_body::UnitEdit::CopyTransform(self.pair[1]));
    }
    fn restore_behavior(&mut self) {
        self.host.write_record(self.pair[0], Change::RestoreBehavior);
    }
    fn copy(&mut self, step: CopyStep) {
        self.host.copy_step(self.pair, step);
    }
    fn shared_queue(&mut self, queue: usize) -> bool {
        let [unit, source] = self.pair;
        queue < self.host.unit_goal_queue_count(unit, source) && queue < self.host.unit_goal_queue_count(unit, unit)
    }

    fn goal(&mut self, queue: usize, index: usize) -> Option<(u64, bool)> {
        let [unit, source] = self.pair;
        if index >= self.host.unit_goal_count(source, queue) {
            return None;
        }
        let goal = self.host.unit_goal_at(source, (queue, index));
        let unload =
            self.host.goal_kind_of(unit, goal) == GOAL_UNLOAD_TRANSPORT && self.read(Query::SamePlayer(source)) != 0;
        Some((goal, unload))
    }

    fn retain(&mut self, link: Query) -> u64 {
        let handle = self.read(link) as u64;
        if handle != 0 {
            self.host.reference_other(self.pair[0], handle);
        }
        handle
    }

    fn upgrades(&mut self) -> [u64; 2] {
        self.pair.map(|target| self.host.unit_upgrade(self.pair[0], target))
    }
}
#[cfg(test)]
fn copy_records<H: CuHost + ?Sized, R>(
    host: &mut H,
    pair: [u64; 2],
    edit: impl FnOnce(&mut RecordedPair<'_, H>) -> R,
) -> R {
    edit(&mut RecordedPair { host, pair })
}

/// `CopyFrom(other)`: a replaced unit's state into this one (position, timers, the record's scaled copies, goals,
/// cargo, links). Returns false for a base-only destination, before any callback.
pub fn copy_from<H: CuHost + ?Sized>(
    h: &mut H,
    unit: u64,
    rts: u64,
    transfer_passengers: impl FnOnce(&mut H, u64, PassengerTransfer),
) -> bool {
    let Some(other) = h.begin_copy(unit, rts) else {
        return false;
    };
    let s = &mut S { h, unit };
    let pair = [unit, other];
    s.h.copy_animation_frame(s.unit, other);
    s.h.copy_animation(s.unit, other);
    let owner = copy_records(s.h, pair, |records| {
        let same_size = records.read(Query::SameTileSize(other)) != 0;
        if same_size {
            records.transform();
        }
        records.copy(CopyStep::State { same_size });
        records.restore_behavior();
        records.copy(CopyStep::Height);
        records.source(Query::Owner) as u64
    });
    if owner != 0 {
        s.h.set_owner(s.unit, owner);
    }
    let angles = if s.h.read_record(s.unit, Query::SameType(other)) != 0 {
        let src_parts = s.h.unit_model_parts(s.unit, other);
        Some(if src_parts > 0 { src_parts.min(s.h.unit_model_parts(s.unit, unit)) } else { 0 })
    } else {
        None
    };
    let playing = copy_records(s.h, pair, |records| {
        if let Some(turrets) = angles {
            records.copy(CopyStep::Angles { turrets });
        }
        records.read(Query::Sound) != 0
    });
    if playing {
        s.h.stop_sound(s.unit, false);
    }
    s.h.copy_sound(s.unit, other);
    // the record's copies and the fractions scaled to this unit's maxima (unit_bulk.rs copy_first)
    let [stats, other_stats] = copy_records(s.h, pair, |records| records.upgrades());
    let camouflage = if s.h.has_camouflage(s.unit) { s.h.camouflage_set(s.unit) } else { 0 };
    copy_records(s.h, pair, |records| {
        let copy_cloakable = camouflage != 0
            && records.source(Query::SetHasType(camouflage)) != 0
            && records.read(Query::SetHasType(camouflage)) != 0;
        records.copy(CopyStep::Scaled { src_upgrade: other_stats, dst_upgrade: stats, copy_cloakable });
    });
    s.h.update_camouflage_command(s.unit);
    let owners = s.h.copy_movement(pair);
    transfer_passengers(s.h, other, owners);
    s.h.take_over_load(s.unit, other);
    let mut i = 0;
    while copy_records(s.h, pair, |records| records.shared_queue(i)) {
        s.h.goal_queue_clear(s.unit, i);
        let mut j = 0;
        while let Some((mut goal, unload)) = copy_records(s.h, pair, |records| records.goal(i, j)) {
            if unload {
                s.h.set_unload_transport(s.unit, goal);
            }
            goal = s.h.goal_clone(s.unit, goal);
            s.h.append_goal_copy(s.unit, crate::units::goals::QueueEntry { goal, index: i });
            j += 1;
        }
        i += 1;
    }
    let research = copy_records(s.h, pair, |records| {
        records.copy(CopyStep::WaypointsAndBuildQueue);
        records.source(Query::Research)
    });
    s.h.play_effect(s.unit, research);
    // the original assigns each of the other unit's containers to itself, which clears them
    s.h.clear_effects(other, crate::tech::area_effect::UnitEffectList::Generated);
    s.h.clear_effects(other, crate::tech::area_effect::UnitEffectList::Affecting);
    let container = copy_records(s.h, pair, |records| {
        records.copy(CopyStep::Production);
        records.retain(Query::HomeBase);
        records.copy(CopyStep::Container);
        records.retain(Query::Container)
    });
    if container != 0 {
        s.h.replace_cargo_with_this(s.unit, (container, other));
    }
    s.h.refresh_goals(s.unit);
    s.h.unit_copy_from(s.unit, rts);
    true
}

/// Human replacements drop harass and cautious. A missing table row
/// counts as no behaviour, even when a saved identifier is still present.
pub(super) fn inherited_behavior(
    current: Option<BehaviorId>,
    human: bool,
    class: Option<BehaviorId>,
    available: impl Fn(&BehaviorId) -> bool,
) -> Option<BehaviorId> {
    current
        .filter(|id| !human || !matches!(*id, BEHAVIOR_HARASS | BEHAVIOR_CAUTIOUS))
        .filter(&available)
        .or_else(|| class.filter(&available))
        .or_else(|| Some(BEHAVIOR_DEFAULT).filter(available))
}

/// Reset falls back to the table default only for a classless unit.
pub(super) fn reset_behavior(
    has_class: bool,
    class: Option<BehaviorId>,
    available: impl Fn(&BehaviorId) -> bool,
) -> Option<BehaviorId> {
    (if has_class { class } else { Some(BEHAVIOR_DEFAULT) }).filter(available)
}

/// Snapshot the previous model after resetting the record or freeing its parts.
/// Model release runs outside both unit borrows and may retire the unit.
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) struct PendingModelRelease {
    #[cfg(not(test))]
    models: crate::geom::model_library::ModelReader,
    pub(super) key: crate::ids::UnitId,
    previous: Option<crate::geom::model_handle::ModelHandle>,
}

impl PendingModelRelease {
    pub(super) fn free_parts(step: super::step::UnitStep<'_>) -> Self {
        let key = step.key.expect("live unit");
        let unit = step.world.units_mut().get_mut(key).expect("live unit");
        LifeUpdate::FreeParts.apply(&mut unit.complex);
        Self {
            key,
            previous: unit.physical_model.model,
            #[cfg(not(test))]
            models: step.world.shared.models.clone(),
        }
    }

    fn finish_free_node(
        self,
        step: super::step::UnitStep<'_>,
        cleared: super::cu_small::ModelPlacement,
        last: bool,
    ) -> Result<bool, crate::ids::UnitId> {
        if step.key != Some(self.key) {
            return Ok(false);
        }
        cleared.install(step.world.units_mut().get_mut(self.key).expect("live unit"));
        super::eu_more::release_node(step.world, step.handle, None)?;
        if last {
            step.world.units_mut().set_holders(self.key, 0);
        }
        Ok(true)
    }

    /// A model or verification callback can retire the original generation.
    /// Only continue destruction if its node was actually released.
    #[cfg(not(test))]
    pub(super) fn free(self, unit: u64, last: bool) -> bool {
        use super::{eu_more, step::UnitStep};
        let cleared = super::cu_small::ModelPlacement::replace(&self.models, self.previous, None);
        match UnitStep::live(unit, |step| self.finish_free_node(step, cleared, last)) {
            Ok(released) => released,
            Err(id) => {
                eu_more::verify_release(&mut eu_more::game::Game, unit, id);
                !last || UnitStep::live(unit, |step| step.key == Some(id) && step.world.units_mut().set_holders(id, 0))
            }
        }
    }

    fn begin(mut step: super::step::UnitStep<'_>, input: EeUnitsComplexResetIn, has_class: bool) -> Option<Self> {
        let key = step.key?;
        let unit = step.world.units_mut().get_mut(key)?;
        LifeUpdate::ResetRecord(input).apply(&mut unit.complex);
        step.change(Change::ResetLinks { has_class });
        Some(Self {
            key,
            previous: step.world.units().get(key)?.physical_model.model,
            #[cfg(not(test))]
            models: step.world.shared.models.clone(),
        })
    }

    fn finish(
        &self,
        world: &mut crate::World,
        cleared: super::cu_small::ModelPlacement,
        queues: usize,
    ) -> QueueCleanup {
        let Some(unit) = world.units_mut().get_mut(self.key) else { return QueueCleanup::Done };
        cleared.install(unit);
        let model = &mut unit.physical_model;
        model.scale = 1.;
        model.location.m = ee_base::math::types::GeTransformation::default().m;
        model.frame = 0;
        LifeUpdate::ResetAppearance { queues }.apply_to_unit(unit)
    }
}

#[cfg(not(test))]
fn reset_model(unit: u64, input: EeUnitsComplexResetIn, has_class: bool, queues: usize) {
    use super::step::UnitStep;
    let Some(reset) = UnitStep::live(unit, |step| PendingModelRelease::begin(step, input, has_class)) else { return };
    let cleared = super::cu_small::ModelPlacement::replace(&reset.models, reset.previous, None);
    let cleanup =
        UnitStep::live(unit, |step| reset.finish(step.world, cleared, queues).after_reset(step.world, reset.key));
    cleanup.release(unit, reset.key, true);
}

#[derive(Clone, Copy)]
struct ResetHeading {
    random: bool,
}

impl super::cu_records::RecordQuery for ResetHeading {
    type Value = (bool, bool, Option<super::cu_records::PendingDraw>);

    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let record = super::rec::unit_in(world, unit);
        let has_class = record.is_some_and(|u| u.unit.mUnitClass.is_some());
        let has_stats = has_class && super::rec::player_handle_in(world, record.and_then(|u| u.rts.mPlayer)) != 0;
        let draw = self.random.then(|| super::cu_records::PendingDraw::Stream(world.shared.random.clone()));
        (has_class, has_stats, draw)
    }

    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        mut read: impl FnMut(super::cu_records::Trace, u64, i64) -> i64,
    ) -> Self::Value {
        use super::cu_records::{PendingDraw, Trace};
        let has_class = Query::HasClass.recorded(peer, &mut read) != 0;
        let has_stats = has_class && read(Trace::HasPlayer, 0, 0) != 0;
        let draw = self.random.then(|| PendingDraw::Recorded(f32::from_bits(read(Trace::Random, 0, 0) as u32)));
        (has_class, has_stats, draw)
    }
}

/// `ResetEEComplexUnit(goal_queues, random_heading)`: every mobile-unit field to its default (the record's through
/// unit_bulk.rs, the heading drawn when asked), `goal_queues` empty goal queues.
pub fn reset<H: CuHost + ?Sized>(h: &mut H, unit: u64, goal_queues: i64, random_heading: bool) {
    let s = &mut S { h, unit };
    s.h.update_life(unit, LifeUpdate::ResetCollections);
    s.h.clear_effects(unit, crate::tech::area_effect::UnitEffectList::Generated);
    s.h.clear_effects(unit, crate::tech::area_effect::UnitEffectList::Affecting);
    s.h.update_life(unit, LifeUpdate::ResetMapState);
    // the record's members, from the class and stats as the original read them (the heading's draw first)
    let (has_class, has_stats, draw) = s.h.read_record(unit, ResetHeading { random: random_heading });
    let heading = draw.map_or(TWO_PI, |draw| draw.generate() * TWO_PI);
    let mut input = if has_class { s.h.reset_defaults(unit, has_stats) } else { EeUnitsComplexResetIn::default() };
    input.heading = heading;
    input.paid_for = has_class && !s.h.is_land_building(s.unit);
    #[cfg(not(test))]
    reset_model(unit, input, has_class, goal_queues as usize);
    #[cfg(test)]
    {
        s.h.update_life(unit, LifeUpdate::ResetRecord(input));
        s.h.write_record(unit, Change::ResetLinks { has_class });
        s.h.clear_model(s.unit);
        s.h.edit_unit(unit, crate::units::uc_body::UnitEdit::ModelScale(1.0));
        s.h.edit_unit(
            unit,
            crate::units::uc_body::UnitEdit::Transform(ee_base::math::types::GeTransformation::default().m),
        );
        s.h.edit_unit(unit, crate::units::uc_body::UnitEdit::ModelFrame(0));
        s.h.update_life(unit, LifeUpdate::ResetAppearance { queues: goal_queues as usize });
        crate::units::cu_world::release_held_units(s.h, unit);
        s.h.update_life(unit, LifeUpdate::ResetAfterRelease);
    }
}

/// `Init(class, placement, player, goal_queues)`: a new unit from its class (collision, hiding, tile, scale, area
/// effects); `placement` the caller's transformation.
pub fn init<H: CuHost + ?Sized>(
    h: &mut H,
    unit: u64,
    class: u64,
    placement: [[f32; 4]; 4],
    player: u64,
    goal_queues: i64,
) {
    let s = &mut S { h, unit };
    let mut t = placement;
    let (x, y) = (t[0][3], t[1][3]);
    s.h.unit_init(s.unit, (class, player as i64));
    reset(s.h, unit, goal_queues, true);
    s.h.initialize_collision(unit, class);
    let tx = s.h.floor_coordinate(s.unit, x);
    let ty = s.h.floor_coordinate(s.unit, y);
    s.h.move_to_tile(s.unit, (tx, ty));
    s.h.update_water_state_off(s.unit);
    if s.h.read_record(s.unit, Query::Class(ClassField::TileSize)) > 1 {
        let offset = s.h.read_record(s.unit, Query::SelectedClass(class, ClassField::TileSize)) as f32 * 0.5 - 0.5;
        t[0][3] += offset;
        t[1][3] += offset;
    }
    s.h.pm_set_location(unit, &t);
    s.h.write_record(unit, Change::InitializeClass(class));
    for i in 0..4 {
        if let Some(template) = s.h.upgrade_area_template(unit, player, i) {
            s.h.install_area_effect(unit, template);
        }
    }
}

/// `FreeNode()`: the turret angles, orbitals, wheels and model freed, then the base unit's data.
pub fn free_node<H: CuHost + ?Sized>(_h: &mut H, unit: u64) {
    #[cfg(test)]
    {
        _h.update_life(unit, LifeUpdate::FreeParts);
        _h.clear_model(unit);
        _h.unit_free_node(unit);
    }
    #[cfg(not(test))]
    {
        super::step::UnitStep::live(unit, PendingModelRelease::free_parts).free(unit, false);
    }
}

/// `SwapGraphic(old, new)`: the unit on another graphic, keeping its animation progress and turret, orbital and
/// wheel angles.
#[allow(clippy::manual_clamp)] // the original's tests, in its order
pub fn swap_graphic<H: CuHost + ?Sized>(h: &mut H, unit: u64, old: u64, new: u64) {
    let s = &mut S { h, unit };
    #[cfg(test)]
    let (state, frame, old, new) = (
        s.h.read_record(s.unit, Query::Animation),
        s.h.model_frame(s.unit),
        AnimationModel { handle: old },
        AnimationModel { handle: new },
    );
    #[cfg(not(test))]
    let (state, frame, old, new) = super::player_units::UnitQuery::Unit(unit)
        .read(|world, handle| {
            let record = world.units().get_by_handle(handle);
            let model = |handle| AnimationModel { handle, assets: world.shared.clone() };
            (
                record.map_or(0, |u| i64::from(u.complex.mAnimation)),
                record.map_or(0, |u| u.physical_model.frame),
                model(old),
                model(new),
            )
        })
        .expect("graphic swap requires a live simulation");
    let old_start = s.h.graphic_start_frame(&old, state);
    // (float)(unsigned long)(frame - start) / (float)count
    let mut fraction = frame.wrapping_sub(old_start) as f32 / s.h.graphic_frame_count(&old, state) as f32;
    if fraction < 0.0 {
        fraction = 0.0;
    } else if fraction > 1.0 {
        fraction = 1.0;
    }
    let count = s.h.graphic_frame_count(&new, state) as f32;
    let start = s.h.graphic_start_frame(&new, state);
    let mut frame = (s.h.float_to_long(s.unit, count * fraction) as u32).wrapping_add(start);
    let last = s.h.graphic_last_frame(&new, state);
    if frame > last {
        frame = last;
    }
    s.h.set_animation_frame(s.unit, i64::from(frame));
    frame = frame.wrapping_add(1);
    if frame > s.h.graphic_last_frame(&new, state) {
        frame = s.h.graphic_start_frame(&new, state);
    }
    #[cfg(test)]
    s.h.edit_unit(s.unit, crate::units::uc_body::UnitEdit::NextFrame(frame as i32));
    #[cfg(not(test))]
    super::step::UnitStep::live(unit, |step| {
        if let Some(u) = step.key.and_then(|id| step.world.units_mut().get_mut(id)) {
            u.complex.mNextFrame = frame as i32;
        }
    });
    // Read the complete replacement before borrowing the unit to apply its old angles.
    let GraphicComponents { turrets: count, orbitals, wheels } = s.h.graphic_components(&new);
    let old_count = if count == 0 { 0 } else { s.h.graphic_num_parts(s.unit, &old) };
    let changes =
        [LifeUpdate::Turrets { count, old_count }, LifeUpdate::Orbitals(orbitals), LifeUpdate::Wheels(wheels)];
    #[cfg(test)]
    for change in changes {
        s.h.update_life(unit, change);
    }
    #[cfg(not(test))]
    super::step::UnitStep::live(unit, |step| {
        if let Some(u) = step.key.and_then(|id| step.world.units_mut().get_mut(id)) {
            for change in changes {
                change.apply(&mut u.complex);
            }
        }
    });
}

/// `ClearGoals(index)`: the queue's goals abandoned from the front until one that suits the unit starts.
pub fn clear_goals<H: CuHost + ?Sized>(h: &mut H, unit: u64, index: i64) {
    let s = &mut S { h, unit };
    s.h.clear_gathered_resource(s.unit);
    // `mGoalQueues.size() <= (unsigned long)inIndex`
    let index = index as u32 as usize;
    if s.h.goal_queue_count(s.unit) <= index {
        return;
    }
    loop {
        if s.h.queue_goal_count(s.unit, index) == 0 {
            break;
        }
        s.h.queue_abandon_front(s.unit, index);
        s.h.queue_pop_front_goal(s.unit, index);
        if index == 0 {
            s.h.write_record(s.unit, Change::Field(Field::ClearActiveGoal));
        }
        s.h.refresh_goals(s.unit);
        if s.h.queue_goal_count(s.unit, index) == 0 {
            continue;
        }
        let goal = s.h.queue_front_goal(s.unit, index);
        if s.h.goal_suits(s.unit, goal) {
            s.h.goal_start(s.unit, goal);
            break;
        }
    }
    s.h.refresh_goals(s.unit);
}

#[cfg(not(test))]
#[derive(Clone, Copy)]
struct StepAsideFootprint(u64);

#[cfg(not(test))]
impl super::cu_records::RecordQuery for StepAsideFootprint {
    type Value = (i64, std::sync::Arc<ee_base::random::RandomStream>);

    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let size = Query::SelectedClass(self.0, ClassField::TileSize).get(world, unit);
        (size, world.shared.random.clone())
    }
}

/// `StepAside(player, class, x, y, force)`: an idle or gathering unit sent to a random free tile around a
/// footprint being placed (a waiting gatherer looks for another spot); true if it was sent away.
pub fn step_aside<H: CuHost + ?Sized>(
    h: &mut H,
    unit: u64,
    player: u64,
    class: u64,
    x: i64,
    y: i64,
    force: bool,
) -> bool {
    let s = &mut S { h, unit };
    let command = if s.h.read_record(s.unit, Query::HasCommand) != 0 { i64::from(s.h.command_type(s.unit)) } else { 0 };
    let unarmed = s.h.read_record(s.unit, Query::Class(ClassField::Family)) == FAMILY_ANIMAL
        && s.h.read_record(s.unit, FloatField::Attack) == 0.0;
    if !((command == ACTION_IDLE || command == ACTION_WAIT_FOR_OPEN_POSITION || command == ACTION_GATHER_RESOURCE)
        && s.h.read_record(s.unit, FloatField::MaxVelocity) > 0.0
        && player != 0
        && (s.h.read_record(s.unit, Query::Friend(player)) != 0 || unarmed || force))
    {
        return false;
    }
    if command == ACTION_WAIT_FOR_OPEN_POSITION {
        // (the port: a waiting unit whose goal is no longer a gather - the original dereferenced the null cast)
        let gather = s.h.gather_goal(s.unit);
        if gather != 0 && s.h.find_gather_spot(s.unit, gather) {
            s.h.start_action(s.unit, ACTION_MOVE_TO_WAITING_AREA);
            s.h.action_changed(s.unit);
        }
        return false;
    }
    #[cfg(not(test))]
    let (size, random) = s.h.read_record(s.unit, StepAsideFootprint(class));
    #[cfg(test)]
    let size = s.h.read_record(s.unit, Query::SelectedClass(class, ClassField::TileSize));
    let (min_x, max_x) = (x - size - 1, x + size + 1);
    let (min_y, max_y) = (y - size - 1, y + size + 1);
    // the original's local tile vector (units round 14: the body's, was a C++ scratch static)
    let mut tiles: Vec<[i32; 2]> = Vec::new();
    for tx in min_x..=max_x {
        if tx != min_x && tx != max_x {
            tiles.push([tx as i32, min_y as i32]);
            tiles.push([tx as i32, max_y as i32]);
        } else {
            for ty in min_y..=max_y {
                tiles.push([tx as i32, ty as i32]);
            }
        }
    }
    #[cfg(not(test))]
    crate::units::uu_direct::ai_random_shuffle(&mut tiles, |min, max| random.generate_int(min, max));
    #[cfg(test)]
    s.h.shuffle_tiles(s.unit, &mut tiles);
    let mut found = false;
    let (mut fx, mut fy) = (0i64, 0i64);
    while let Some(tile) = tiles.pop() {
        (fx, fy) = (tile[0] as i64, tile[1] as i64);
        found = s.h.can_stand_on(s.unit, (fx, fy));
        if found {
            break;
        }
    }
    if !found {
        return false;
    }
    let goal = s.h.new_location_goal([fx as i32 as f32 + 0.5, fy as i32 as f32 + 0.5]);
    s.h.set_goal(s.unit, goal, (command == ACTION_GATHER_RESOURCE, 0));
    s.h.start_action(s.unit, ACTION_PREPARE_TO_MOVE);
    s.h.action_changed(s.unit);
    true
}

/// `IsNextToTile(x, y)`: the unit's tile, or one of the side or corner tiles around its footprint.
pub fn is_next_to_tile<H: CuHost + ?Sized>(h: &mut H, unit: u64, x: i64, y: i64) -> bool {
    let s = &mut S { h, unit };
    let tx = s.h.read_record(s.unit, Query::TileX);
    let ty = s.h.read_record(s.unit, Query::TileY);
    if tx == x && ty == y {
        return true;
    }
    // the original's local point vector (units round 14: the body's, was a C++ scratch static)
    let mut points: Vec<crate::units::uu_tiles::Tile> = Vec::new();
    for corners in [false, true] {
        s.h.scratch_ring(unit, corners, &mut points);
        if points.iter().any(|p| x == i64::from(p[0]) && y == i64::from(p[1])) {
            return true;
        }
    }
    false
}

/// `UpdateFanaticismColor`'s function statics: the effect's two colours, the colour, the time last computed
/// (the original's file static `sU563238`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanaticismColors {
    pub cloaked: [f32; 3],
    pub base: [f32; 3],
    pub color: [f32; 3],
    pub time: u32,
}

impl FanaticismColors {
    /// the originals' first values
    pub const START: Self = Self { cloaked: [0.9, 0.0, 0.0], base: [0.6, 0.5, 0.5], color: [0.5, 0.5, 0.5], time: 0 };
}

/// `UpdateFanaticismColor()`: a fanatic unit's colour pulses between the effect's two colours; it ends when the
/// time runs out.
#[cfg(test)]
pub fn update_fanaticism_color<H: CuHost + ?Sized>(h: &mut H, unit: u64, c: &mut FanaticismColors) {
    if let Some(colors) = fanaticism_pulse(h, unit, || *c) {
        *c = colors;
    }
}

/// Inactive and expired cloaks never need the shared palette. Take a copy only
/// after those checks, and only replace it when this tick computed a new color.
/// None of the host calls may run while the palette's World is borrowed.
#[cfg(test)]
fn fanaticism_pulse<H: CuHost + ?Sized>(
    h: &mut H,
    unit: u64,
    load: impl FnOnce() -> FanaticismColors,
) -> Option<FanaticismColors> {
    let s = &mut S { h, unit };
    if s.h.read_record(s.unit, Query::HasCloakTime) == 0 {
        return None;
    }
    let now = s.h.game_time(s.unit);
    if now > s.h.read_record(s.unit, Query::CloakTime) as u32 {
        s.h.write_record(s.unit, Change::Field(Field::Tinted(false)));
        s.h.write_record(s.unit, Change::Field(Field::ClearCloakedTime));
        return None;
    }
    let mut c = load();
    let changed = now != c.time;
    if changed {
        let period = s.h.fanaticism_period();
        let mut p = [0.0f32; 6];
        for (k, v) in p.iter_mut().enumerate() {
            *v = s.h.fanaticism_param(k as i64 + 1);
        }
        let left = (s.h.read_record(s.unit, Query::CloakTime) as u32).wrapping_sub(s.h.game_time(s.unit));
        c = FanaticismColors::sample(now, left, period, p);
    }
    s.h.edit_unit(unit, crate::units::uc_body::UnitEdit::Color(c.tint()));
    changed.then_some(c)
}

/// The first two checksum flags only inspect record fields. Keep their
/// wrapping sums separate so the store can check both in a single walk.
pub(super) fn record_checksums(flags: u32, mut read: impl FnMut(Query) -> i64) -> [u32; 2] {
    let mut parts = [0u32; 2];
    if flags & 1 != 0 {
        for q in [Query::HitPoints, Query::TileY, Query::TileX] {
            parts[0] = parts[0].wrapping_add(read(q) as u32);
        }
    }
    if flags & 2 != 0 {
        for q in [
            Query::TimesUpdated,
            Query::ComplexLocation(0),
            Query::HasActiveGroup,
            Query::ComplexCommand,
            Query::ComplexLocation(1),
            Query::ComplexLocation(2),
            Query::Height,
        ] {
            parts[1] = parts[1].wrapping_add(read(q) as u32);
        }
    }
    parts
}

/// `GetChecksum(flags)`: the unit's out-of-sync checksum of the selected parts (the tile and hit points; the
/// physics, the floats as their bits; the goals; the area effects), plus the base unit's; summed as the `long`s
/// they were.
pub fn get_checksum<H: CuHost + ?Sized>(h: &mut H, unit: u64, flags: u32) -> i64 {
    let s = &mut S { h, unit };
    let [tile, physics] = record_checksums(flags, |q| s.h.read_record(s.unit, q));
    let mut sum = tile.wrapping_add(physics) as i32;

    if flags & 0x20 != 0 {
        let mut i = 0;
        while i < s.h.goal_queue_count(s.unit) {
            let count = s.h.queue_goal_count(s.unit, i);
            for j in 0..count {
                sum = sum.wrapping_add(s.h.goal_checksum(s.unit, (i, j)));
            }
            i += 1;
        }
    }
    if flags & 8 != 0 {
        let mut k = 0;
        while k < s.h.affecting_count(s.unit) {
            sum = sum.wrapping_add(s.h.affecting_checksum(s.unit, k));
            k += 1;
        }
        let mut k = 0;
        while k < s.h.generated_count(s.unit) {
            sum = sum.wrapping_add(s.h.area_effect_checksum(s.unit, k));
            k += 1;
        }
    }
    s.h.unit_checksum(i64::from(flags)).wrapping_add(sum) as i64
}

impl FanaticismColors {
    fn sample(now: u32, left: u32, period: i32, p: [f32; 6]) -> Self {
        let cloaked = [p[0], p[1], p[2]];
        let base = [p[3], p[4], p[5]];
        let mut phase = (left % (period.wrapping_mul(2) as u32)) as i32;
        if phase > period {
            phase = period * 2 - phase;
        }
        let fraction = phase as f32 / period as f32;
        let rest = 1.0 - fraction;
        let color = std::array::from_fn(|k| base[k] * rest + cloaked[k] * fraction);
        Self { cloaked, base, color, time: now }
    }

    fn tint(self) -> ee_base::math::types::GeColor {
        let [red, green, blue] = self.color;
        ee_base::math::types::GeColor { red, green, blue }
    }
}

/// Only the first active pulse of a tick needs a sample from the effect catalog.
/// Do not hold the world while reading the catalog's table lock.
struct PulseSample {
    effects: std::sync::Arc<crate::world::graphic_effects::GraphicEffects>,
    key: crate::ids::UnitId,
    now: u32,
    left: u32,
}

impl PulseSample {
    fn begin(step: crate::units::step::UnitStep<'_>, now: u32) -> Option<Self> {
        let key = step.key?;
        let unit = step.world.units().get(key)?;
        let end = unit.complex.mCloaked;
        if end == 0 {
            return None;
        }
        if now > end {
            let c = &mut step.world.units_mut().get_mut(key)?.complex;
            c.mIsTinted = false;
            c.mCloaked = 0;
            return None;
        }
        let colors = step.world.fanaticism_colors;
        if colors.time == now {
            crate::units::uc_body::UnitEdit::Color(colors.tint()).apply_in(step.world, step.handle);
            return None;
        }
        Some(Self { key, now, left: end.wrapping_sub(now), effects: step.world.shared.graphic_effects.clone() })
    }

    fn finish(self, step: crate::units::step::UnitStep<'_>, period: i32, params: [f32; 6]) {
        if Some(self.key) != step.key {
            return;
        }
        let colors = FanaticismColors::sample(self.now, self.left, period, params);
        crate::units::uc_body::UnitEdit::Color(colors.tint()).apply_in(step.world, step.handle);
        step.world.fanaticism_colors = colors;
    }
}

#[cfg(not(test))]
pub(crate) fn pulse_live_colors(unit: u64) {
    use crate::units::step::UnitStep;
    let pending = UnitStep::live(unit, |step| {
        let now = crate::world::WorldView::from_world(step.world).map_or(0, |w| w.game_time() as u32);
        PulseSample::begin(step, now)
    });
    if let Some(sample) = pending {
        let effect = sample
            .effects
            .fields(crate::game_ids::EEGraphicEffectID::kGraphicEffectFanaticismEffect as u32)
            .unwrap_or_default();
        let params = [effect.mParam1, effect.mParam2, effect.mParam3, effect.mParam4, effect.mParam5, effect.mParam6];
        UnitStep::live(unit, |step| sample.finish(step, effect.mIntParam1, params));
    }
}

/// Class properties and model scale are installed in one edit after placement.
#[derive(Default)]
pub(super) struct InitialProperties {
    scale: f32,
    cargo_room: i32,
    collision_radius: f32,
    category: u32,
    deletable: bool,
}

impl InitialProperties {
    pub(super) fn read(class: &crate::world::UnitClass) -> Self {
        Self {
            scale: class.fields.mScale,
            cargo_room: class.fields.mTransportCapacity,
            collision_radius: class.fields.mInnerCollisionSphere,
            category: class.fields.mCategory,
            deletable: class.fields.mIsDeletable,
        }
    }
    pub(super) fn install(self, unit: &mut crate::world::Unit) {
        unit.physical_model.scale = self.scale;
        let cx = &mut unit.complex;
        cx.mCargoRoom = self.cargo_room;
        cx.mCollisionRadius = self.collision_radius;
        cx.mIsCitizen = matches!(i64::from(self.category), CATEGORY_LAND_CITIZEN | CATEGORY_NAVAL_CITIZEN);
        cx.mIsDeletable = self.deletable;
    }
}

/// Media records copied under one graphic lock, detached before any unit edits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphicComponents {
    pub turrets: usize,
    pub orbitals: Vec<EeUnitsOrbital>,
    pub wheels: Vec<EeUnitsWheel>,
}

/// One uninterrupted local edit. No media or host callback is needed while
/// applying a change to the borrowed unit.
#[derive(Clone, Debug, PartialEq)]
pub enum LifeUpdate {
    ResetCollections,
    ResetMapState,
    ResetRecord(EeUnitsComplexResetIn),
    ResetAppearance { queues: usize },
    ResetAfterRelease,
    FreeParts,
    LoadParts(GraphicComponents),
    Turrets { count: usize, old_count: usize },
    Orbitals(Vec<EeUnitsOrbital>),
    Wheels(Vec<EeUnitsWheel>),
}

/// Detached goal queues are destroyed only after the arena borrow ends.
/// An initial clear detaches the full list, while shrinking removes one tail
/// queue at a time so its destructor can observe the remaining queues.
#[allow(clippy::vec_box)]
pub(super) enum QueueCleanup {
    Done,
    Removed(Vec<Box<crate::units::goals::EeUnitsGoalQueue>>),
    Excess(Box<crate::units::goals::EeUnitsGoalQueue>, usize),
    Held(super::cu_world::HeldRelease),
}

impl QueueCleanup {
    /// Resolve the first held reference in the same borrow that sees the
    /// queues complete. Empty lists can finish the reset immediately.
    fn after_reset(self, world: &mut crate::World, id: crate::ids::UnitId) -> Self {
        match self {
            Self::Done => {
                super::cu_world::HeldRelease::next(world, id, usize::MAX, true).map_or(Self::Done, Self::Held)
            }
            pending => pending,
        }
    }

    /// The original generation, never the reusable address, identifies the
    /// next queue after a destructor reenters the simulation.
    #[cfg(not(test))]
    pub(super) fn release(mut self, unit: u64, id: crate::ids::UnitId, reset: bool) {
        loop {
            match self {
                Self::Done => return,
                Self::Removed(queues) => {
                    for mut queue in queues {
                        queue.clear_owned(&mut crate::units::goals::Goals);
                    }
                    return;
                }
                Self::Excess(mut queue, count) => {
                    queue.clear_owned(&mut crate::units::goals::Goals);
                    if count == 0 && !reset {
                        return;
                    }
                    self = super::step::UnitStep::live(unit, |step| {
                        let Some(owner) = step.world.units_mut().get_mut(id) else { return Self::Done };
                        let next = if count == 0 { Self::Done } else { Self::pop(owner, count) };
                        if reset {
                            next.after_reset(step.world, id)
                        } else {
                            next
                        }
                    });
                }
                Self::Held(held) => return held.run(unit, true),
            }
        }
    }

    pub(super) fn pop(unit: &mut crate::world::Unit, count: usize) -> Self {
        unit.pop_owned_goal_queue().map_or(Self::Done, |queue| Self::Excess(queue, count - 1))
    }
}

impl LifeUpdate {
    pub(super) fn apply_to_unit(self, unit: &mut crate::world::Unit) -> QueueCleanup {
        let queues = match &self {
            Self::ResetCollections => {
                reset_collections(&mut unit.complex);
                if let Some(path) = &mut unit.waypoints {
                    path.clear();
                }
                return QueueCleanup::Removed(unit.drain_owned_goal_queues());
            }
            Self::ResetAppearance { queues } => Some(*queues),
            _ => None,
        };
        self.apply(&mut unit.complex);
        if let Some(len) = queues {
            let current = unit.goal_queues().len();
            if len < current {
                return QueueCleanup::pop(unit, current - len);
            }
            crate::units::goals::resize_unit_goal_queues(unit, len);
        }
        QueueCleanup::Done
    }

    pub fn apply(self, cx: &mut EeUnitsComplexUnitFields) {
        match self {
            Self::ResetCollections => reset_collections(cx),
            Self::ResetMapState => reset_map_state(cx),
            Self::ResetRecord(input) => crate::units::unit_bulk::ee_units_complex_reset(cx, &input),
            Self::ResetAppearance { .. } => reset_appearance(cx),
            Self::ResetAfterRelease => reset_after_release(cx),
            Self::LoadParts(mut parts) => {
                cx.mTurretAngles = vec![0.; parts.turrets];
                cx.mNumOrbitals = parts.orbitals.len() as u32;
                cx.mOrbitals = parts.orbitals;
                for wheel in &mut parts.wheels {
                    wheel.angle = 0.;
                }
                cx.mNumWheels = parts.wheels.len() as u32;
                cx.mWheels = parts.wheels;
            }
            Self::FreeParts => {
                cx.mTurretAngles.clear();
                cx.mOrbitals.clear();
                cx.mNumOrbitals = 0;
                cx.mWheels.clear();
                cx.mNumWheels = 0;
            }
            Self::Turrets { count, old_count } => {
                cx.mTurretAngles.truncate(old_count);
                cx.mTurretAngles.resize(count, 0.0);
            }
            Self::Orbitals(mut parts) => {
                for (part, old) in parts.iter_mut().zip(&cx.mOrbitals).take(cx.mNumOrbitals as usize) {
                    part.angle = old.angle;
                }
                cx.mNumOrbitals = parts.len() as u32;
                cx.mOrbitals = parts;
            }
            Self::Wheels(mut parts) => {
                for (part, old) in parts.iter_mut().zip(&cx.mWheels).take(cx.mNumWheels as usize) {
                    part.angle = old.angle;
                }
                cx.mNumWheels = parts.len() as u32;
                cx.mWheels = parts;
            }
        }
    }
}

/// Copy only angles shared by the two models. Keep the destination model's
/// radii, speeds and any additional parts.
fn copy_part_angles(dst: &mut EeUnitsComplexUnitFields, src: &EeUnitsComplexUnitFields, turrets: usize) {
    let n = turrets.min(src.mTurretAngles.len()).min(dst.mTurretAngles.len());
    dst.mTurretAngles[..n].copy_from_slice(&src.mTurretAngles[..n]);
    let n = dst.mNumOrbitals.min(src.mNumOrbitals) as usize;
    for (part, old) in dst.mOrbitals.iter_mut().zip(&src.mOrbitals).take(n) {
        part.angle = old.angle;
    }
    let n = dst.mNumWheels.min(src.mNumWheels) as usize;
    for (part, old) in dst.mWheels.iter_mut().zip(&src.mWheels).take(n) {
        part.angle = old.angle;
    }
}

#[cfg(not(test))]
pub(crate) mod game {
    use super::*;
    use crate::units::cu_body::game::Game;

    /// `EEComplexUnit::StepAside(player, class, x, y, force)` on `unit`.
    pub fn ee_units_cu_step_aside(unit: u64, actors: (u64, u64), tile: (i64, i64), force: bool) -> bool {
        step_aside(&mut Game::default(), unit, actors.0, actors.1, tile.0, tile.1, force)
    }
}

#[cfg(test)]
#[path = "cu_life_tests.rs"]
mod tests;
