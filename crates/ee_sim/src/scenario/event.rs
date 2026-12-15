//! The data-driven events and their effects (`src/Empire Earth/Scenario Manager/EEEvent.cpp`; the scenario editor
//! lane's round 4): `EEEvent::LoadEvents`, `Trigger`, `RunEffect` with its EVRN record, the handlers (the button,
//! the tech tree's media, the unit model and sounds, the conversions, the attributes with their EVAT records and
//! the rescale walks, the sound, research, obsolescence and prerequisites, the gather rates) and the pathfinding
//! functor's step. Unit views are copied before effects run. List links are refreshed
//! after mutations to preserve the original order of iteration.
//!
//! The capture records (EVRN, EVAT, EVUN's unit steps and walks, EVHP) are built here with the C++'s bytes: the
//! player's and the upgrade's blocks are the records `EETechCapturePlayer` and `EETechCaptureUpgrade` wrote.

// the C++ member names; c_long/c_ulong are 32 bits on Windows
#![allow(non_snake_case, clippy::unnecessary_cast)]

use crate::ids::{StatsHandle, TechNodeId};
use std::num::NonZeroUsize;
use std::os::raw::c_uchar;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use crate::app::capture_record::Record;
use crate::tech::effects::{
    self, EeTechAttributeOp, EeTechEffectHandler, EeTechEffectValues, EeTechUnitView, EeTechUnitWalk,
    EE_TECH_UNIT_BUILT, EE_TECH_UNIT_CARRIED, EE_TECH_UNIT_COMPLEX, EE_TECH_UNIT_ON_TILE,
};
use crate::units::upgrade_media::MediaSlot;
use crate::world::player_fields::EeUnitsPlayerFields;
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;
use crate::world::unit_class_fields::EeUnitsUnitClassFields;

/// One effect of an event (`EEEventEffect`, ee/EEEvent.h's typedef of this record: a dbeffects row of 88 bytes on
/// every target; provisional names from the tech tree's readers).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScenarioEvEffect {
    pub mUnused1: i32,
    pub mUnusedID: i32,
    /// +0x08 the absolute value (0x1ca591/0x1ca5df: used when +0x0c/+0x10 are 0)
    pub mValue: f32,
    /// +0x0c the offset added to the base
    pub mOffset: f32,
    /// +0x10 the factor of the value
    pub mFactor: f32,
    /// +0x14 a gUnitClassTable index (< EEUnitClassCount())
    pub mUnitClass: i32,
    /// +0x18 a unit class (kind 0x13: its media)
    pub mNewUnitClass: i32,
    pub mUnitSet: i32,
    /// +0x20
    pub mKind: i32,
    /// +0x24 an EEMedia index (kind 6)
    pub mMediaIndex: i32,
    /// +0x28 a tech tree id (kind 9)
    pub mTechnology: i32,
    /// +0x2c (kind 2: 0x28 = an area effect)
    pub mAttribute: i32,
    /// +0x30 an EESoundObject index (kinds 0xf..0x12, 0x14, 0x15)
    pub mSoundID: i32,
    /// +0x34 an EEButtonObject index (kind 1)
    pub mButton: i32,
    /// +0x38 an EEAEManager index (kind 2)
    pub mAreaEffect: i32,
    pub mTerrainType: i32,
    pub mUnused2: i32,
    /// +0x44 (RunEffect 0x1ca7cf: while loading (gLoadingSavedGame) only effects with 1 run)
    pub mRunOnLoad: c_uchar,
    pub mUnused3: c_uchar,
    pub mUnused4: u16,
    pub mUnused5: i32,
    pub mUnused6: i32,
    pub mUnused7: i32,
    /// (sizeof 0x58)
    pub mUnused8: i32,
}

// the dbeffects record's size (tools/eedata specgen reads this assert)
const _: () = assert!(std::mem::size_of::<EeScenarioEvEffect>() == 88);

impl EeScenarioEvEffect {
    /// Decodes one 88-byte little-endian `dbeffects` row (`EEEventEffect`).
    pub fn from_le_bytes(b: &[u8; 88]) -> Self {
        let i32_at = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let f32_at = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        Self {
            mUnused1: i32_at(0),
            mUnusedID: i32_at(4),
            mValue: f32_at(8),
            mOffset: f32_at(12),
            mFactor: f32_at(16),
            mUnitClass: i32_at(20),
            mNewUnitClass: i32_at(24),
            mUnitSet: i32_at(28),
            mKind: i32_at(32),
            mMediaIndex: i32_at(36),
            mTechnology: i32_at(40),
            mAttribute: i32_at(44),
            mSoundID: i32_at(48),
            mButton: i32_at(52),
            mAreaEffect: i32_at(56),
            mTerrainType: i32_at(60),
            mUnused2: i32_at(64),
            mRunOnLoad: b[68],
            mUnused3: b[69],
            mUnused4: u16::from_le_bytes([b[70], b[71]]),
            mUnused5: i32_at(72),
            mUnused6: i32_at(76),
            mUnused7: i32_at(80),
            mUnused8: i32_at(84),
        }
    }
}

/// Unit and linked complex-unit data used by a single effect or capture step.
#[derive(Default)]
pub struct EventUnit {
    pub id: u32,
    pub class: u64,
    pub complex: u64,
    pub next: u64,
    pub view: EeTechUnitView,
}

impl EventUnit {
    pub(super) fn read(w: &crate::World, handle: u64) -> Self {
        let Some(unit) = crate::world::UnitView::from_world_handle(w, handle) else { return Self::default() };
        let class = unit.class_in(w);
        let complex = unit.complex_unit_handle_in(w);
        let mut flags = 0;
        let mut flight_time = 0;
        if unit.has_tile_node() {
            flags |= EE_TECH_UNIT_ON_TILE;
        }
        if complex != 0 {
            flags |= EE_TECH_UNIT_COMPLEX;
            if let Some(cx) = unit.complex_unit_in(w).filter(crate::world::UnitView::is_complex) {
                flight_time = cx.complex_fields().mFlightTime;
                if cx.is_built() {
                    flags |= EE_TECH_UNIT_BUILT;
                }
                if w.units().handle_of_opt(cx.previous_part_id()) != 0 {
                    flags |= EE_TECH_UNIT_CARRIED;
                }
            }
        }
        Self {
            id: unit.id(),
            class: class.as_ref().map_or(0, |c| c.handle()),
            complex,
            next: w.units().handle_of_opt(unit.next_id()),
            view: EeTechUnitView {
                unit_type: class.map_or(0, |c| c.unit_type() as i32),
                hit_points: unit.hit_points() as i32,
                flight_time,
                flags,
            },
        }
    }
}

/// Class metadata needed by media and attribute changes. Keep only values,
/// so subsequent effects can freely mutate the world.
#[derive(Clone, Copy)]
pub struct EventClass {
    pub handle: u64,
    pub unit_type: u32,
}

impl From<&crate::world::UnitClass> for EventClass {
    fn from(class: &crate::world::UnitClass) -> Self {
        Self { handle: class.as_handle(), unit_type: class.fields.mUnitType }
    }
}

/// Resolve the class, its latest applicable media effect, and the player's
/// upgrade slot together. Release the world before loading a model or sound.
pub(super) struct MediaTarget<'a> {
    pub effect: &'a EeScenarioEvEffect,
    pub id: i32,
}

impl crate::units::player::PlayerQuery for MediaTarget<'_> {
    type Output = Option<(EventClass, StatsHandle)>;

    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let class = EventClass::from(world.unit_classes().at(self.effect.mUnitClass as u32 as usize)?);
        let latest = crate::tech::nodes::LatestEffect {
            id: self.id,
            unit_type: class.unit_type as i32,
            kind: self.effect.mKind,
        };
        if !latest.read(world, player) {
            return None;
        }
        let upgrade = *world.player_by_handle(player)?.objects.upgrades.get(class.unit_type as usize)?;
        Some((class, StatsHandle::from_u64(upgrade)?))
    }
}

/// A kind-3 research event can select the source class from the supplied
/// unit instead of the event row. Membership must use that same source.
pub struct ConversionSource {
    pub technology: i32,
    pub unit: u64,
    pub set: u32,
}

impl crate::units::player::PlayerQuery for ConversionSource {
    type Output = Option<(u32, bool)>;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        let node = crate::tech::nodes::PlayerTechnology(self.technology).read(world, player)?;
        if world.tech().node_data(node).expect("live node data").fields.mKind != 3 {
            return None;
        }
        let from = EventUnit::read(world, self.unit).view.unit_type as u32;
        Some((from, crate::app::unit_sets::contains_in(world, self.set as usize, from)))
    }
}

/// A unit class in one player's upgrade table.
#[derive(Clone, Copy)]
pub struct ClassTarget {
    pub player: u64,
    pub unit_type: u32,
}

/// Resolves the replacement class only after the player walk found candidates.
/// The queue still moves when the destination class is absent in an older save.
pub(super) fn prepare_conversion(
    world: &mut crate::World,
    source: ClassTarget,
    to: u32,
    mode: effects::EeTechConversion,
) -> u64 {
    let target = world.unit_classes().at(to as usize).map(|class| (class.as_handle(), class.fields.mTechnology));
    if mode.delay_new_class {
        if let Some((_, tech)) = target {
            let tree = world.player_by_handle(source.player).and_then(|p| p.objects.mTechnologies);
            if let Some(node) = tree.and_then(|tree| world.tech().tree_get(tree, tech)) {
                let delay = &mut world.tech_mut().fields_mut(node).mResearchDelay;
                *delay = delay.wrapping_add(1);
            }
        }
    }
    if mode.move_queued {
        if let Some(player) = world.player_by_handle_mut(source.player) {
            player.fields.mQueued.move_improvements(source.unit_type, to);
        }
    }
    target.map_or(0, |t| t.0)
}

pub(super) fn change_max_hp(
    upgrade: Option<&mut EeUnitsUnitClassUpgradeFields>,
    base: i32,
    factor: f32,
    values: &EeTechEffectValues,
) -> (u32, i32) {
    let old = upgrade.as_ref().map_or(0, |f| f.mMaxHitPoints as u32);
    let new = effects::max_hit_points(base, factor, old, values) as i32;
    if let Some(fields) = upgrade {
        fields.mMaxHitPoints = new;
    }
    (old, new)
}

/// Conversion snapshots the candidate handles, never their state. Keep the
/// pending writes here so each callback completes before sampling the next unit.
pub struct ConversionWalk {
    pub(super) start: Option<(ClassTarget, u32, effects::EeTechConversion)>,
    pub(super) class: u64,
    pub(super) restore: Option<u64>,
    pub(super) units: std::vec::IntoIter<u64>,
}

impl ConversionWalk {
    fn next<H: EvHost + ?Sized>(&mut self, h: &mut H) -> Option<(u64, EventUnit)> {
        if self.start.is_none() && self.restore.is_none() {
            return self.units.next().map(|unit| (unit, h.unit_state(unit)));
        }
        h.edit_records(|records| records.advance_conversion(self))
    }
}

/// Effects read live records, post UI updates and mutate game objects through this host.
pub trait EventEffects {
    fn loading(&mut self) -> bool;
    fn player(&mut self, index: i32) -> u64;
    fn player_id(&mut self, player: u64) -> u32;
    fn current_player(&mut self) -> u64;
    fn class_info(&mut self, index: u32) -> Option<EventClass>;
    /// A live slot validated against both the class table and the player upgrades.
    fn upgrade(&mut self, player: u64, index: usize) -> Option<StatsHandle>;
    fn unit_state(&mut self, unit: u64) -> EventUnit;
    fn first_unit(&mut self, player: u64) -> u64;
    fn unit_handles(&mut self, player: u64) -> Vec<u64>;
    fn pending(&mut self, player: u64, index: usize) -> Option<u64>;
    fn tree_node(&mut self, player: u64, technology: i32) -> Option<TechNodeId>;
    fn node_class(&mut self, node: TechNodeId) -> u32;
    fn conversion_source(&mut self, player: u64, source: ConversionSource) -> Option<(u32, bool)>;
    fn research(&mut self, node: TechNodeId) -> i32;
    fn tree_media(&mut self, player: u64, media: i32);
    fn media_target(&mut self, player: u64, effect: &EeScenarioEvEffect, id: i32) -> Option<(EventClass, StatsHandle)>;
    fn make_area_effects(&mut self, complex: u64);
    fn sight(&mut self, unit: u64, on: bool);
    fn set_flight(&mut self, unit: u64, value: i32);
    fn set_hit_points(&mut self, unit: u64, value: i32);
    fn set_button(&mut self, node: TechNodeId, button: u32);
    fn button(&mut self, index: u32) -> Option<NonZeroUsize>;
    fn class_media(&mut self, target: ClassTarget, slot: MediaSlot, value: NonZeroUsize);
    fn group_starts_with(&mut self, player: u64, index: usize, class: u64) -> bool;
    fn refresh_group(&mut self, group: usize);
    fn background(&mut self);
    fn model(&mut self, index: u32) -> Option<NonZeroUsize>;
    fn upgrade_model(&mut self, upgrade: StatsHandle) -> u64;
    fn swap_graphic(&mut self, unit: u64, old: u64, model: NonZeroUsize);
    fn sound(&mut self, index: i32) -> Option<NonZeroUsize>;
    fn play(&mut self, sound: NonZeroUsize);
    fn obsolete(&mut self, player: u64, technology: i32);
    fn prerequisite(&mut self, player: u64, technology: i32, id: i32);
    fn change_max_hp(&mut self, upgrade: Option<StatsHandle>, base: i32, values: &EeTechEffectValues) -> (u32, i32);
    fn replace_queued(&mut self, player: u64, class: u64, technology: i32);
    fn replace_unit(&mut self, request: crate::units::uu_body::Replacement) -> u64;
}

/// EVUN headers distinguish before/after sight walks, rescaling,
/// area-effect updates, and conversions with their flags.
pub enum WalkRecord {
    Sight { effect: i32, unit_type: i32, enabled: bool },
    Rescale { effect: i32, unit_type: i32, flight: bool, pending: bool, old: u32, new: i32 },
    Area { effect: i32, unit_type: i32 },
    Conversion { effect: i32, from: u32, flags: i32, to: u32 },
}
impl WalkRecord {
    fn fields(self) -> [i32; 5] {
        match self {
            Self::Sight { effect, unit_type, enabled } => [i32::from(enabled), effect, unit_type, 0, 0],
            Self::Rescale { effect, unit_type, flight, pending, old, new } => {
                [2 + i32::from(flight) * 2 + i32::from(pending), effect, unit_type, old as i32, new]
            }
            Self::Area { effect, unit_type } => [6, effect, unit_type, 0, 0],
            Self::Conversion { effect, from, flags, to } => [7, effect, from as i32, flags, to as i32],
        }
    }
}

/// One event slot, detached before dispatch so a callback can change later slots.
#[derive(Clone, Copy)]
pub struct EventStep {
    pub key: u32,
    pub effect: Option<EeScenarioEvEffect>,
    pub enabled: bool,
}

/// Playback and capture share the same effect ordering.
pub trait EvHost: EventEffects {
    type Records: EventEdits;
    fn edit_records<R>(&mut self, edit: impl FnOnce(&mut Self::Records) -> R) -> R;
    /// `EESimCaptureRecord::Active()`.
    fn capturing(&mut self) -> bool;
    fn record(&self, tag: u32) -> Record;
    /// A record committed.
    fn commit(&mut self, record: &Record);
    /// EVUN: one unit of a walk (`UnitSteps::push`: dropped when not capturing).
    fn unit_step(&mut self, unit: EventUnit, applies: bool, value: i32);
    /// EVUN: the walk's record (`UnitSteps::commit`).
    fn unit_walk(&mut self, record: WalkRecord);
    /// EVHP (`ee_tech_capture_rescale`).
    fn rescale(&mut self, what: i32, unit: u32, value: i32, old: u32, new: i32, amount: f32);
    /// `ee_units_uu_player_units_of_type(unit_type, index)` into an empty list.
    fn units_of_type(&mut self, unit_type: i32, index: i32) -> Vec<u64>;
    /// Snapshot class handles in table order before applying any upgrades.
    fn classes_in_set(&mut self, set: u32) -> Vec<u64>;
    fn event_step(&mut self, event: i32, index: usize) -> (usize, Option<EventStep>);
    /// `class`'s `EeUnitsUnitClassFields`.
    fn class_fields(&mut self, class: u64) -> EeUnitsUnitClassFields;
    /// Mutates `upgrade`'s `EeUnitsUnitClassUpgradeFields`.
    fn with_upgrade_fields<R: Default>(
        &mut self,
        upgrade: Option<StatsHandle>,
        f: impl FnOnce(&mut EeUnitsUnitClassUpgradeFields) -> R,
    ) -> R {
        self.edit_records(|records| records.fields(upgrade).map(f).unwrap_or_default())
    }
}

/// Scenario edits share one borrow of the upgrade, player, class and
/// unit-set tables. Effects that invoke gameplay code finish this borrow first.
pub trait EventEdits {
    fn player_fields(&mut self, player: u64) -> Option<&mut EeUnitsPlayerFields>;
    fn convert_levels(&mut self, source: ClassTarget, to: u32) -> (u64, i32);
    fn advance_conversion(&mut self, walk: &mut ConversionWalk) -> Option<(u64, EventUnit)>;
    fn fields(&mut self, upgrade: Option<StatsHandle>) -> Option<&mut EeUnitsUnitClassUpgradeFields>;
    fn class_upgrade(&mut self, target: ClassTarget) -> Option<StatsHandle>;
    fn unit_types_in_set(&mut self, set: u32) -> Vec<u32>;
    fn set_name(&mut self, upgrade: Option<StatsHandle>, resource: f32);
    fn set_range(&mut self, upgrade: Option<StatsHandle>, value: f32);
    fn set_velocity(&mut self, upgrade: Option<StatsHandle>, value: f32);
}

impl ClassTarget {
    pub(super) fn upgrade_in(self, world: &crate::World) -> Option<StatsHandle> {
        let index = self.unit_type as usize;
        if self.player == 0 || index >= world.unit_classes().len() {
            return None;
        }
        StatsHandle::from_u64(*world.player_by_handle(self.player)?.objects.upgrades.get(index)?)
    }
}

impl EventEdits for crate::World {
    fn player_fields(&mut self, player: u64) -> Option<&mut EeUnitsPlayerFields> {
        let id = self.player_id_of_addr(player as usize)?;
        Some(&mut self.player_mut(id)?.fields)
    }

    /// Snapshot the source levels before touching the destination. Both slots may
    /// reference the same upgrade, and either class may be missing from an old save.
    /// The caller replaces queued technology only after releasing the world borrow.
    fn convert_levels(&mut self, source: ClassTarget, to: u32) -> (u64, i32) {
        let Some(player) = self.player_by_handle(source.player) else { return (0, 0) };
        let slot = |i: u32| player.objects.upgrades.get(i as usize).copied().unwrap_or_default();
        let target = slot(to);
        let origin = slot(source.unit_type);
        if let Some(levels) = self.upgrade(origin).map(|upgrade| upgrade.levels) {
            if let Some((upgrade, classes)) = self.upgrade_and_class_table_mut(target) {
                let (own, projectile) = upgrade.linked_classes(classes);
                let mut record = crate::units::improvement::Record { upgrade, classes: (own, projectile), file: () };
                crate::units::improvement::copy_levels_to(&mut record, &levels);
            }
        }
        let class = |handle| self.upgrade(handle)?.class_id().and_then(|id| self.class(id));
        (class(origin).map_or(0, crate::world::UnitClass::as_handle), class(target).map_or(0, |c| c.fields.mTechnology))
    }

    fn advance_conversion(&mut self, walk: &mut ConversionWalk) -> Option<(u64, EventUnit)> {
        if let Some((source, to, mode)) = walk.start.take() {
            walk.class = prepare_conversion(self, source, to, mode);
        }
        // Restore the last replacement even if there is no next unit.
        if let Some(unit) = walk.restore.take() {
            crate::units::uc_body::UnitEdit::RestoreBehavior.apply_in(self, unit);
        }
        walk.units.next().map(|u| (u, EventUnit::read(self, u)))
    }

    fn fields(&mut self, upgrade: Option<StatsHandle>) -> Option<&mut EeUnitsUnitClassUpgradeFields> {
        Some(&mut self.upgrade_mut(upgrade?.raw_u64())?.fields)
    }
    fn class_upgrade(&mut self, target: ClassTarget) -> Option<StatsHandle> {
        let handle = target.upgrade_in(self)?;
        self.upgrade(handle.raw_u64())?;
        Some(handle)
    }
    fn unit_types_in_set(&mut self, set: u32) -> Vec<u32> {
        crate::app::unit_sets::unit_types_in(self, set as usize)
    }
    fn set_name(&mut self, upgrade: Option<StatsHandle>, resource: f32) {
        let id = ee_base::random::float_to_long(resource) as u16;
        // The immutable string table is local. A missing resource reuses
        // the last successful lookup, including one for a missing upgrade.
        if let Some(text) = ee_base::util::strings::resource_string_for_get(id) {
            self.scenario_ev_text = text;
        }
        let name = self.scenario_ev_text.clone();
        if let Some(upgrade) = self.upgrade_mut(StatsHandle::opt_u64(upgrade)) {
            upgrade.name_mut().assign_bytes(&name);
        }
    }
    fn set_range(&mut self, upgrade: Option<StatsHandle>, value: f32) {
        let Some((u, classes)) = self.upgrade_and_class_table_mut(StatsHandle::opt_u64(upgrade)) else { return };
        let Some(own) = u.class_id().and_then(|id| classes.get(id)) else { return };
        let projectile = own.links.mProjectileClass.and_then(|id| classes.get(id));
        crate::units::improve::ee_units_upgrade_set_range(
            &mut u.fields,
            &own.fields,
            projectile.map(|p| &p.fields),
            value,
        );
    }
    fn set_velocity(&mut self, upgrade: Option<StatsHandle>, value: f32) {
        let Some((u, classes)) = self.upgrade_and_class_table_mut(StatsHandle::opt_u64(upgrade)) else { return };
        let Some(own) = u.class_id().and_then(|id| classes.get(id)) else { return };
        crate::units::stats::ee_units_upgrade_set_max_velocity(&mut u.fields, &own.fields, value);
    }
}

fn tag(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

struct Ev<'a, H: EvHost + ?Sized> {
    h: &'a mut H,
}

impl<'a, H: EvHost + ?Sized> Ev<'a, H> {
    fn player_or(&mut self, player: u64, index: i32) -> u64 {
        if player == 0 {
            self.h.player(index)
        } else {
            player
        }
    }
    /// EVUN observes the same unit state as the walk until a callback can mutate it.
    fn step(&mut self, state: EventUnit, applies: bool, value: i32) {
        if self.h.capturing() {
            self.h.unit_step(state, applies, value);
        }
    }

    /// `EEEvent::Trigger`.
    fn trigger(&mut self, event: i32, id: i32, actor: EventActor, first: (usize, Option<EventStep>)) -> i32 {
        let mut result = 0;
        let EventActor { player_index, player, unit } = actor;
        // Fix the loop bound once but resolve subsequent slots after each callback.
        let (count, mut step) = first;
        for i in 0..count {
            if i != 0 {
                step = self.h.event_step(event, i).1;
            }
            if let Some(slot) = step {
                result = self.run_effect(slot, player_index, id, player, unit);
            }
        }
        result
    }

    /// `EEEvent::RunEffect`: the EVRN record around the run.
    fn run_effect(&mut self, step: EventStep, index: i32, id: i32, player: u64, unit: u64) -> i32 {
        if !self.h.capturing() {
            return self.run_uncaptured(step, index, id, player, unit);
        }
        let mut r = self.h.record(tag(b"EVRN"));
        let EventStep { key, effect: e, enabled } = step;
        r.u32(key);
        r.i32(e.map_or(-1, |e| e.mKind));
        r.i32(e.map_or(-1, |e| e.mAttribute));
        r.i32(if player != 0 { self.h.player_id(player) as i32 } else { index as i32 });
        r.i32(id as i32);
        r.i32(if unit != 0 { self.h.unit_state(unit).id as i32 } else { -1 });
        let loading = self.h.loading();
        r.u32((if loading { 1 } else { 0 }) | (if enabled { 2 } else { 0 }));
        let result = self.run_uncaptured(step, index, id, player, unit);
        r.i32(result as i32);
        self.h.commit(&r);
        result
    }

    /// `EEEvent::RunEffectUncaptured`: the handler of the effect's kind.
    fn run_uncaptured(&mut self, step: EventStep, index: i32, id: i32, player: u64, unit: u64) -> i32 {
        let player_index = if player != 0 { self.h.player_id(player) as i32 } else { index };
        let EventStep { key: k, effect, enabled } = step;
        let known = effect.is_some();
        let e = effect.unwrap_or_default();
        let loading = self.h.loading();
        let handler = effects::effect_handler(known, e.mKind, loading, e.mRunOnLoad, enabled);
        match handler {
            EeTechEffectHandler::Refused => 9,
            EeTechEffectHandler::UnknownKind => 3,
            EeTechEffectHandler::Nothing | EeTechEffectHandler::Kind7 => 0,
            EeTechEffectHandler::Attribute => self.attribute(k as i32, &e, player_index, player),
            EeTechEffectHandler::Prerequisite => {
                let p = self.player_or(player, player_index);
                if p == 0 {
                    return 9;
                }
                self.h.prerequisite(p, e.mTechnology, id);
                0
            }
            EeTechEffectHandler::Obsolete => {
                let p = self.player_or(player, player_index);
                if p == 0 {
                    return 9;
                }
                self.h.obsolete(p, e.mTechnology);
                0
            }
            EeTechEffectHandler::UnitModel => self.unit_model(&e, player_index, id, player),
            EeTechEffectHandler::TechTreeMedia => {
                let p = self.player_or(player, player_index);
                if p == 0 {
                    return 0;
                }
                self.h.tree_media(p, e.mMediaIndex);
                self.h.background();
                if p == self.h.current_player() {
                    self.h.background();
                }
                0
            }
            EeTechEffectHandler::Research => {
                let p = self.player_or(player, player_index);
                if p == 0 {
                    return 9;
                }
                let node = self.h.tree_node(p, e.mTechnology);
                if let Some(node) = node {
                    self.h.research(node)
                } else {
                    0
                }
            }
            EeTechEffectHandler::Button => self.button(&e, player_index, player),
            EeTechEffectHandler::Sound => {
                let Some(sound) = self.h.sound(e.mSoundID) else { return 9 };
                self.h.play(sound);
                0
            }
            EeTechEffectHandler::UnitSound => self.unit_sound(&e, player_index, id, player),
            EeTechEffectHandler::ConvertUnits => self.convert(k as i32, &e, player_index, id, unit),
        }
    }

    /// `SetEventButton`.
    fn button(&mut self, e: &EeScenarioEvEffect, index: i32, player: u64) -> i32 {
        let p = self.player_or(player, index);
        let node = self.h.tree_node(p, e.mTechnology);
        let button = self.h.button(e.mButton as u32);
        let (Some(node), Some(button)) = (node, button) else { return 9 };
        self.h.set_button(node, e.mButton as u32);
        let class_index = self.h.node_class(node);
        if let Some(EventClass { handle: class, unit_type }) = self.h.class_info(class_index) {
            self.h.class_media(ClassTarget { player: p, unit_type }, MediaSlot::Button, button);
            if !self.h.loading() && p == self.h.current_player() {
                for i in 0..20 {
                    if self.h.group_starts_with(p, i, class) {
                        self.h.refresh_group(i + 1);
                    }
                }
            }
        }
        0
    }

    /// `SetEventUnitModel`.
    fn unit_model(&mut self, e: &EeScenarioEvEffect, index: i32, id: i32, player: u64) -> i32 {
        let p = self.player_or(player, index);
        let Some((EventClass { handle: class, unit_type }, upgrade)) = self.h.media_target(p, e, id) else {
            return 9;
        };
        let Some(model) = self.h.model(e.mMediaIndex as u32) else { return 9 };
        let old = self.h.upgrade_model(upgrade);
        self.h.class_media(ClassTarget { player: p, unit_type }, MediaSlot::Model, model);
        let mut u = self.h.first_unit(p);
        while u != 0 {
            let complex = self.h.unit_state(u).complex;
            if complex != 0
                && self.h.unit_state(complex).class == class
                && self.h.with_upgrade_fields(Some(upgrade), |f| f.mMediaCount) as u32 > 0
            {
                self.h.swap_graphic(complex, old, model);
            }
            u = self.h.unit_state(u).next;
        }
        0
    }

    /// `SetEventUnitSound`.
    fn unit_sound(&mut self, e: &EeScenarioEvEffect, index: i32, id: i32, player: u64) -> i32 {
        let p = self.player_or(player, index);
        let Some((EventClass { unit_type, .. }, _)) = self.h.media_target(p, e, id) else {
            return 9;
        };
        let Some(sound) = self.h.sound(e.mSoundID) else { return 9 };
        let slot = match e.mKind {
            0xf => MediaSlot::AcknowledgeFirst,
            0x10 => MediaSlot::Creation,
            0x11 => MediaSlot::Death,
            0x12 => MediaSlot::SelectionFirst,
            0x14 => MediaSlot::AcknowledgeSecond,
            0x15 => MediaSlot::SelectionSecond,
            _ => return 0,
        };
        self.h.class_media(ClassTarget { player: p, unit_type }, slot, sound);
        0
    }

    /// `ConvertEventUnits`.
    fn convert(&mut self, k: i32, e: &EeScenarioEvEffect, index: i32, id: i32, unit: u64) -> i32 {
        let p = self.h.player(index);
        let to = e.mNewUnitClass as u32;
        let mut result = 0;
        let source = if unit != 0 && p != 0 {
            self.h.conversion_source(p, ConversionSource { technology: id, unit, set: e.mUnitSet as u32 })
        } else {
            None
        };
        let (from, in_set) = source.unwrap_or((e.mUnitClass as u32, false));
        let conversion = effects::conversion(unit != 0, in_set, true, id as i32);
        let units = if conversion.single {
            vec![unit]
        } else {
            let (from_class, technology) =
                self.h.edit_records(|records| records.convert_levels(ClassTarget { player: p, unit_type: from }, to));
            self.h.replace_queued(p, from_class, technology);
            self.h.units_of_type(from as i32, index)
        };
        if !units.is_empty() {
            let mut walk = ConversionWalk {
                start: Some((ClassTarget { player: p, unit_type: from }, to, conversion)),
                class: 0,
                restore: None,
                units: units.into_iter(),
            };
            let mut new = 0;
            while let Some((u, state)) = walk.next(self.h) {
                let step = effects::conversion_unit(&state.view);
                if step == 0 {
                    self.step(state, false, 0);
                    continue;
                }
                let replace = step == 2;
                self.step(state, replace, (new != 0) as i32);
                if replace {
                    new = self.h.replace_unit(crate::units::uu_body::Replacement {
                        unit: u,
                        player: i64::from(index as u32),
                        class: walk.class,
                    });
                }
                if conversion.set_behavior && new != 0 {
                    walk.restore = Some(new);
                }
            }
        } else {
            result = 3;
        }
        let flags = (if unit != 0 { 1 } else { 0 })
            | (if in_set { 2 } else { 0 })
            | (if result == 3 { 4 } else { 0 })
            | (if id == 0x413 || id == 0x138d { 8 } else { 0 });
        self.h.unit_walk(WalkRecord::Conversion { effect: k, from, flags, to });
        result
    }

    /// `EERescaleUnit`.
    #[allow(clippy::too_many_arguments)]
    fn rescale_unit(
        &mut self,
        u: u64,
        flight: bool,
        walk: EeTechUnitWalk,
        class_type: u32,
        old: u32,
        new: i32,
        capture: bool,
    ) {
        let mut state = self.h.unit_state(u);
        let EventUnit { id, view, .. } = state;
        let step = effects::unit_step(walk, &view, class_type as i32, old as u32, new as i32);
        if !step.rescaled {
            self.step(state, false, 0);
            return;
        }
        if capture {
            let value = if flight { view.flight_time } else { view.hit_points };
            self.h.rescale(if flight { 1 } else { 0 }, id, value, old, new, step.amount);
            // EVHP runs first. Preserve the fresh EVUN read after this callback.
            state = self.h.unit_state(u);
        }
        self.step(state, step.applies, step.value as i32);
        if step.applies && flight {
            self.h.set_flight(u, step.value);
        } else if step.applies {
            self.h.set_hit_points(u, step.value);
        }
    }

    /// `EERescaleUnits`: the player's units, then its pending units.
    #[allow(clippy::too_many_arguments)]
    fn rescale_units(&mut self, p: u64, flight: bool, class_type: u32, old: u32, new: i32, capture: bool, k: i32) {
        let mut u = self.h.first_unit(p);
        while u != 0 {
            let walk = if flight { EeTechUnitWalk::FlightTime } else { EeTechUnitWalk::HitPoints };
            self.rescale_unit(u, flight, walk, class_type, old, new, capture);
            u = self.h.unit_state(u).next;
        }
        self.h.unit_walk(WalkRecord::Rescale {
            effect: k,
            flight,
            pending: false,
            unit_type: class_type as i32,
            old,
            new,
        });
        let mut j = 0;
        while let Some(u) = self.h.pending(p, j) {
            let walk = if flight { EeTechUnitWalk::FlightTime } else { EeTechUnitWalk::PendingHitPoints };
            self.rescale_unit(u, flight, walk, class_type, old, new, capture);
            j += 1;
        }
        self.h.unit_walk(WalkRecord::Rescale {
            effect: k,
            flight,
            pending: true,
            unit_type: class_type as i32,
            old,
            new,
        });
    }

    /// `EETechCapturePlayer`.
    fn capture_player(&mut self, r: &mut Record, p: u64) {
        if p == 0 {
            r.i32(-1);
            return;
        }
        let id = self.h.player_id(p);
        self.h.edit_records(|records| Self::player_block(r, id, records.player_fields(p).as_deref()));
    }

    /// Writes only to this local record. The host receives it after all borrows end.
    fn player_block(r: &mut Record, id: u32, fields: Option<&EeUnitsPlayerFields>) {
        r.i32(id as i32);
        r.i32(fields.map_or(0, |f| f.mPopulationLimitBonus));
        r.f32(fields.map_or(0., |f| f.mTributeFee));
        r.u32(fields.map_or(0, |f| f.mBB44 as u32));
    }

    /// The player-only attributes run no callbacks, so both EVAT snapshots
    /// describe exactly one edit to a single player record.
    fn player_attribute(
        &mut self,
        player: u64,
        op: EeTechAttributeOp,
        values: &EeTechEffectValues,
        mut capture: Option<&mut Record>,
    ) {
        let id = if capture.is_some() { self.h.player_id(player) } else { 0 };
        self.h.edit_records(|records| {
            let mut fields = records.player_fields(player);
            if let Some(call) = capture.as_deref_mut() {
                Self::player_block(call, id, fields.as_deref());
            }
            if let Some(pf) = fields.as_deref_mut() {
                match op {
                    EeTechAttributeOp::PopulationBonus => {
                        pf.mPopulationLimitBonus = effects::population_bonus(pf.mPopulationLimitBonus, values);
                    }
                    EeTechAttributeOp::TributeFee => pf.mTributeFee = values.factor,
                    EeTechAttributeOp::PlayerFlag => pf.mBB44 = true,
                    _ => unreachable!("player attribute"),
                }
            }
            if let Some(call) = capture {
                call.u32(0);
                call.i32(0);
                Self::player_block(call, id, fields.as_deref());
            }
        });
    }

    /// `EETechCaptureUpgrade`: the record's bytes up to `mIsInitialized`, the two media counts written as 0.
    fn capture_upgrade(&mut self, r: &mut Record, upgrade: Option<StatsHandle>) {
        if upgrade.is_none() {
            r.u32(0);
            return;
        }
        let bytes = self.h.with_upgrade_fields(upgrade, |f| upgrade_bytes(f));
        r.bytes(&bytes);
    }

    /// `ApplyEventAttribute` with its EVAT records.
    fn attribute(&mut self, k: i32, e: &EeScenarioEvEffect, index: i32, player: u64) -> i32 {
        let p = self.player_or(player, index);
        let mut classes = Vec::new();
        let mut result: i32 = 0;
        let capture = self.h.capturing();
        let mut call = self.h.record(tag(b"EVAT"));
        if capture {
            call.u32(0);
            call.i32(k as i32);
            call.i32(e.mAttribute);
            call.i32(index as i32);
        }
        let values = EeTechEffectValues { value: e.mValue, offset: e.mOffset, factor: e.mFactor };
        let op = effects::attribute(e.mAttribute);
        if p != 0
            && matches!(
                op.op,
                EeTechAttributeOp::PopulationBonus | EeTechAttributeOp::TributeFee | EeTechAttributeOp::PlayerFlag
            )
        {
            self.player_attribute(p, op.op, &values, capture.then_some(&mut call));
            if capture {
                self.h.commit(&call);
            }
            return 0;
        }
        if capture {
            self.capture_player(&mut call, p);
        }
        if p != 0 {
            let mut class = 0;
            if e.mUnitClass != -1 {
                class = self.h.class_info(e.mUnitClass as u32).map_or(0, |c| c.handle);
                classes.push(class);
            }
            if class == 0 && e.mUnitSet != -1 {
                classes = self.h.classes_in_set(e.mUnitSet as u32);
            }
            for &class in &classes {
                let cf = self.h.class_fields(class);
                let unit_type = cf.mUnitType;
                let upgrade = self.h.upgrade(p, unit_type as usize);
                let mut rec = self.h.record(tag(b"EVAT"));
                if capture {
                    rec.u32(1);
                    rec.i32(k as i32);
                    rec.i32(unit_type as i32);
                    self.capture_upgrade(&mut rec, upgrade);
                }
                result = self.attribute_class(
                    k,
                    e,
                    &values,
                    op.op,
                    op.index as usize,
                    p,
                    index,
                    player,
                    class,
                    &cf,
                    upgrade,
                    capture,
                    result,
                );
                if capture {
                    rec.i32(result as i32);
                    self.capture_upgrade(&mut rec, upgrade);
                    self.h.commit(&rec);
                }
            }
        } else {
            result = 9;
        }
        if capture {
            call.u32(classes.len() as u32);
            call.i32(result as i32);
            self.capture_player(&mut call, p);
            self.h.commit(&call);
        }
        result
    }

    /// One class of `ApplyEventAttribute`'s switch; the result as it stands after the case.
    #[allow(clippy::too_many_arguments)]
    fn attribute_class(
        &mut self,
        k: i32,
        e: &EeScenarioEvEffect,
        v: &EeTechEffectValues,
        op: EeTechAttributeOp,
        i: usize,
        p: u64,
        index: i32,
        player: u64,
        class: u64,
        cf: &EeUnitsUnitClassFields,
        upgrade: Option<StatsHandle>,
        capture: bool,
        result: i32,
    ) -> i32 {
        match op {
            EeTechAttributeOp::Attack => self.h.with_upgrade_fields(upgrade, |u| {
                u.mAttack = effects::apply_f32(cf.mAttack as f32, u.mAttack, v);
            }),
            EeTechAttributeOp::ReloadTime => self.h.with_upgrade_fields(upgrade, |u| {
                u.mReloadTime = effects::apply_i32(cf.mReloadTime as i32, u.mReloadTime as i32, v) as i32;
            }),
            EeTechAttributeOp::Range => {
                self.h.edit_records(|records| {
                    if let Some(fields) = records.fields(upgrade) {
                        let range = effects::apply_f32(cf.mRange, fields.mRange, v);
                        records.set_range(upgrade, range);
                    }
                });
            }
            EeTechAttributeOp::LineOfSight => {
                for u in self.h.unit_handles(p) {
                    let state = self.h.unit_state(u);
                    let applies = effects::sight_applies(&state.view, cf.mUnitType as i32);
                    self.step(state, applies, 0);
                    if applies {
                        self.h.sight(u, false);
                    }
                }
                self.h.unit_walk(WalkRecord::Sight { effect: k, unit_type: cf.mUnitType as i32, enabled: false });
                self.h.with_upgrade_fields(upgrade, |u| {
                    u.mLineOfSight = effects::apply_f32(cf.mLineOfSight, u.mLineOfSight, v);
                });
                for u in self.h.unit_handles(p) {
                    let state = self.h.unit_state(u);
                    let applies = effects::sight_applies(&state.view, cf.mUnitType as i32);
                    self.step(state, applies, 0);
                    if applies {
                        self.h.sight(u, true);
                    }
                }
                self.h.unit_walk(WalkRecord::Sight { effect: k, unit_type: cf.mUnitType as i32, enabled: true });
            }
            EeTechAttributeOp::AreaEffect => self.h.with_upgrade_fields(upgrade, |u| {
                u.mAreaEffect = effects::apply_f32(cf.mAreaEffect, u.mAreaEffect, v);
            }),
            EeTechAttributeOp::MaxHitPoints => {
                let (old, new) = self.h.change_max_hp(upgrade, cf.mHitPoints as i32, v);
                if old != 0 && !self.h.loading() {
                    self.rescale_units(p, false, cf.mUnitType, old, new, capture, k);
                }
            }
            EeTechAttributeOp::MaxVelocity => {
                self.h.edit_records(|records| {
                    if let Some(fields) = records.fields(upgrade) {
                        let velocity = effects::apply_f32(cf.mMaxVelocity, fields.mMaxVelocity, v);
                        records.set_velocity(upgrade, velocity);
                    }
                });
            }
            EeTechAttributeOp::FlightTime => {
                let (old, new) = self.h.with_upgrade_fields(upgrade, |u| {
                    let old = u.mFlightTime as u32;
                    let new = effects::apply_i32(cf.mFlightTime as i32, u.mFlightTime as i32, v) as i32;
                    u.mFlightTime = new;
                    (old, new)
                });
                if old != 0 && !self.h.loading() {
                    self.rescale_units(p, true, cf.mUnitType, old, new, capture, k);
                }
            }
            EeTechAttributeOp::Leadership => self.h.with_upgrade_fields(upgrade, |u| {
                u.mLeadership = effects::apply_f32(cf.mLeadership as f32, u.mLeadership, v);
            }),
            EeTechAttributeOp::Armor => self.h.with_upgrade_fields(upgrade, |u| {
                u.mArmor[i] = effects::apply_f32(cf.mArmor[i] as f32, u.mArmor[i], v);
            }),
            EeTechAttributeOp::Nothing => {}
            EeTechAttributeOp::GatherTime => {
                // ApplyEventGatherRate
                if upgrade.is_some() {
                    self.h.with_upgrade_fields(upgrade, |u| {
                        u.mGatherTimes[i] =
                            effects::gather_time(u.mGatherTimes[i] as i32, cf.mGatherTimes[i] as i32, v) as i32;
                    });
                }
            }
            EeTechAttributeOp::ConvertsPriests => self.h.with_upgrade_fields(upgrade, |u| u.mConvertsPriests = true),
            EeTechAttributeOp::ConvertsBuildings => {
                self.h.with_upgrade_fields(upgrade, |u| u.mConvertsBuildings = true)
            }
            EeTechAttributeOp::AreaEffectTemplate => return self.area_effect(k, e, index, player, class, upgrade),
            EeTechAttributeOp::PowerRegeneration => self.h.with_upgrade_fields(upgrade, |u| {
                u.mPowerRegeneration =
                    effects::apply_i32(cf.mPowerRegeneration as i32, u.mPowerRegeneration as i32, v) as i32;
            }),
            EeTechAttributeOp::Terrain => {
                if effects::terrain_type_valid(e.mTerrainType) {
                    self.h.edit_records(|records| {
                        if let Some(u) = records.fields(upgrade) {
                            u.mTerrainMask = effects::terrain_mask(u.mTerrainMask, e.mTerrainType, e.mValue != 0.);
                        }
                        // Members may alias the direct target. Apply the stricter
                        // set comparison second, in the original member order.
                        for unit_type in records.unit_types_in_set(e.mUnitSet as u32) {
                            let handle = records.class_upgrade(ClassTarget { player: p, unit_type });
                            if let Some(f) = records.fields(handle) {
                                f.mTerrainMask = effects::terrain_mask(f.mTerrainMask, e.mTerrainType, e.mValue == 1.);
                            }
                        }
                    });
                }
            }
            EeTechAttributeOp::Regeneration => self.h.with_upgrade_fields(upgrade, |u| {
                u.mRegeneration = effects::apply_i32(cf.mRegeneration as i32, u.mRegeneration as i32, v) as i32;
            }),
            EeTechAttributeOp::Power => self.h.with_upgrade_fields(upgrade, |u| {
                u.mPower = effects::apply_i32(cf.mPower as i32, u.mPower as i32, v) as i32;
            }),
            EeTechAttributeOp::Name => {
                self.h.edit_records(|records| records.set_name(upgrade, e.mValue));
            }
            _ => return 9,
        }
        result
    }

    /// `SetEventAreaEffect` (the player the caller's own, else the index's).
    fn area_effect(
        &mut self,
        k: i32,
        e: &EeScenarioEvEffect,
        index: i32,
        player: u64,
        class: u64,
        upgrade: Option<StatsHandle>,
    ) -> i32 {
        let p = self.player_or(player, index);
        if class != 0 {
            self.h.with_upgrade_fields(upgrade, |u| u.mAreaEffectTemplates[0] = e.mAreaEffect as i32);
            if !self.h.loading() {
                let class_type = self.h.class_fields(class).mUnitType;
                for u in self.h.unit_handles(p) {
                    let state = self.h.unit_state(u);
                    let applies = effects::area_effect_applies(&state.view, class_type as i32);
                    let complex = state.complex;
                    self.step(state, applies, 0);
                    if applies {
                        self.h.make_area_effects(complex);
                    }
                }
                self.h.unit_walk(WalkRecord::Area { effect: k, unit_type: class_type as i32 });
            }
        }
        0
    }
}

/// `EETechCaptureUpgrade`'s block: its size, then the record's bytes before `mIsInitialized` with `mMediaCount` and
/// `mButtonLoadCount` written as 0.
pub fn upgrade_bytes(f: &EeUnitsUnitClassUpgradeFields) -> Vec<u8> {
    // Serialize EeUnitsUnitClassUpgradeFields up to mIsInitialized in the exact C ABI
    // (32-bit long, little-endian, 0xE4 = 228 bytes) layout expected by golden_cpp.txt.
    // mMediaCount and mButtonLoadCount are written as 0 (presentation-only counters).
    let mut out = Vec::with_capacity(4 + 228);
    out.extend_from_slice(&228u32.to_le_bytes());
    for v in [
        f.mAreaEffectScale,
        f.mConversionResistance,
        f.mConversionRate,
        f.mCostScale,
        f.mBuildTimeScale,
        f.mScale,
        f.mRange,
        f.mAreaEffect,
        f.mLineOfSight,
        f.mAcceleration,
        f.mMaxVelocity,
        f.mAngularAcceleration,
        f.mMaxAngularVelocity,
        f.mTurretMaxAngularVelocity,
        f.mBC,
        f.mLaunchSpeed,
        f.mInverseAcceleration,
        f.mInverseAngularAcceleration,
        f.mInverseMaxAngularVelocity,
        f.mInverseMaxVelocity,
        f.mInverseTurretMaxAngularVelocity,
        f.mAttack,
        f.mLeadership,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in f.mArmor {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&f.mCameraFocus.to_le_bytes());
    for v in f.mAreaEffectTemplates {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&f.mWonderUnitSet.to_le_bytes());
    for v in f.mGatherTimes {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for v in [
        f.mPowerRegeneration,
        f.mFlightTime,
        f.mWorkRate,
        f.mReloadTime,
        f.mMaxObjectCarry,
        f.mRepairRate,
        f.mMaxHitPoints,
        f.mPower,
        f.mCarryAmount,
        f.mHealingPoints,
        0, // mMediaCount
        0, // mButtonLoadCount
        f.mRegeneration,
    ] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&f.mTerrainMask.to_le_bytes());
    out.extend_from_slice(&[
        u8::from(f.mCanFireOverWalls),
        u8::from(f.mBuildsOnElevation),
        u8::from(f.mConvertsBuildings),
        u8::from(f.mConvertsPriests),
    ]);
    debug_assert_eq!(out.len(), 4 + 228);
    out
}

/// `EEEvent::Trigger` over a host.
pub fn trigger<H: EvHost + ?Sized>(h: &mut H, event: i32, index: i32, id: i32, player: u64, unit: u64) -> i32 {
    let player_index = if player != 0 { h.player_id(player) as i32 } else { index };
    let first = h.event_step(event, 0);
    Ev { h }.trigger(event, id, EventActor { player_index, player, unit }, first)
}

// ---- the tables (were EEEvent.cpp's `gEventEffects` and `EEEvent::sEvents`)

/// An event (`EEEvent`): its owned effect indices (4 bytes each in the file), count, and id.
#[derive(Debug, Default)]
pub struct EeScenarioEvent {
    /// The effect indices (empty when none).
    pub effects: Vec<i32>,
    /// Count read from the file (`mNumEffects`).
    pub mNumEffects: u32,
    pub mID: u32,
}

/// Every dbeffects record and every dbevents row with its owned effect list.
#[derive(Debug, Default)]
pub struct EvTable {
    /// EETechTree temporarily suppresses events while applying changes.
    suppressed: Arc<AtomicBool>,
    effects: Vec<EeScenarioEvEffect>,
    events: Vec<EeScenarioEvent>,
}

/// The database files distinguish scalar reads from record blocks.
trait EventFile {
    fn open_read(&mut self);
    fn length_or(&self, fallback: u32) -> u32;
    fn number(&mut self) -> (u32, i32);
    fn block(&mut self, out: &mut [u8]) -> i32;
}

impl EventFile for ee_base::fs::CppFile {
    fn open_read(&mut self) {
        self.open(1);
    }
    fn length_or(&self, mut fallback: u32) -> u32 {
        self.length(&mut fallback);
        fallback
    }
    fn number(&mut self) -> (u32, i32) {
        let mut n = 0;
        let status = self.read_i32(&mut n);
        (n as u32, status)
    }
    fn block(&mut self, out: &mut [u8]) -> i32 {
        self.read_text(out).0
    }
}

/// Research can trigger other technology operations. Keep only the gate
/// alive across callbacks and restore its prior state on every exit.
#[must_use]
pub(crate) struct EventSuppression {
    gate: Arc<AtomicBool>,
    previous: bool,
}

impl Drop for EventSuppression {
    fn drop(&mut self) {
        self.gate.store(self.previous, Ordering::Relaxed);
    }
}

impl EvTable {
    #[cfg(test)]
    pub(crate) fn from_records(events: Vec<EeScenarioEvent>, effects: Vec<EeScenarioEvEffect>) -> Self {
        Self { events, effects, ..Default::default() }
    }

    pub(crate) fn suppress(&self) -> EventSuppression {
        // The simulation serializes research. This flag carries no other data.
        EventSuppression { gate: self.suppressed.clone(), previous: self.suppressed.swap(true, Ordering::Relaxed) }
    }

    fn enabled(&self) -> bool {
        !self.suppressed.load(Ordering::Relaxed)
    }

    fn install(&mut self, table: Self) {
        self.effects = table.effects;
        self.events = table.events;
    }

    /// Read complete effect records, then event headers and their index lists.
    /// The original returns the last count or index read status and reuses the
    /// effect file length when the event length query fails.
    fn load(events: &mut impl EventFile, effects: &mut impl EventFile) -> (Self, i32) {
        events.open_read();
        effects.open_read();
        let effect_length = effects.length_or(0);
        let mut data = vec![0; effect_length as usize / 88 * 88];
        if !data.is_empty() {
            effects.block(&mut data);
        }
        let mut table = Self {
            effects: data.as_chunks::<88>().0.iter().map(EeScenarioEvEffect::from_le_bytes).collect(),
            ..Default::default()
        };
        let length = events.length_or(effect_length);
        let mut position = 0u32;
        let mut result = 0;
        while position.wrapping_add(108) <= length {
            events.block(&mut [0; 100]);
            let (id, _) = events.number();
            let (count, status) = events.number();
            result = status;
            position = position.wrapping_add(108).wrapping_add(count.wrapping_mul(4));
            let mut row = EeScenarioEvent { mID: id, mNumEffects: count, ..Default::default() };
            if count != 0 {
                let mut bytes = vec![0; (count as usize).wrapping_mul(4)];
                result = events.block(&mut bytes);
                row.effects = bytes.as_chunks::<4>().0.iter().copied().map(i32::from_le_bytes).collect();
            }
            table.events.push(row);
        }
        (table, result)
    }

    /// `EEEvent::GetEventEffect(index)` (None past the table).
    pub fn effect_by_index(&self, index: u32) -> Option<EeScenarioEvEffect> {
        self.effects.get(index as usize).copied()
    }

    /// `EEEvent::Get(id)` (None for an id off the table).
    pub fn event_by_id(&self, id: i32) -> Option<&EeScenarioEvent> {
        usize::try_from(id).ok().and_then(|i| self.events.get(i))
    }

    pub(crate) fn event_step(
        &self,
        id: i32,
        index: Option<usize>,
        missing_key: Option<u32>,
    ) -> (usize, Option<EventStep>) {
        let row = self.event_by_id(id);
        let count = row.map_or(0, |event| event.mNumEffects as usize);
        let Some(index) = index else { return (count, None) };
        let key = row
            .filter(|_| index < count)
            .and_then(|event| event.effects.get(index))
            .map(|&id| id as u32)
            .or(missing_key);
        (count, key.map(|key| EventStep { key, effect: self.effect_by_index(key), enabled: self.enabled() }))
    }
}

/// A tree without a player uses its saved index. A bound player uses its
/// own gameplay ID, even while staged outside the active roster.
struct EventActor {
    player_index: i32,
    player: u64,
    unit: u64,
}

impl EventActor {
    fn from_tree(world: &crate::World, tree: crate::ids::TechTreeId, unit: Option<crate::ids::UnitId>) -> Self {
        let tree = world.tech().tree_fields(tree);
        let player = tree.mPlayer.raw() as u64;
        let player_index = if player == 0 {
            tree.mPlayerIndex
        } else {
            world.player_by_handle(player).map_or(0, |p| p.raw_id() as i32)
        };
        Self { player_index, player, unit: world.units().handle_of_opt(unit) }
    }
}

/// Apply live effects and collect capture records for one event.
#[cfg(not(test))]
pub struct EeScenarioEvGame<'a, C> {
    pub(super) scene: super::world_views::ScenarioContext<'a>,
    // Keep the original world's registration alive, but look up the active
    // UI for each dispatch: earlier effects can replace it.
    pub(super) owner: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
    game: std::marker::PhantomData<C>,
    recording: std::sync::Arc<crate::app::capture::Recording>,
    unit_steps: crate::tech::capture_rec::UnitSteps,
}

#[cfg(not(test))]
impl<C: crate::scenario::effect_bindings::EffectBindings> EvHost for EeScenarioEvGame<'_, C> {
    fn capturing(&mut self) -> bool {
        self.recording.active()
    }
    fn record(&self, tag: u32) -> Record {
        Record::for_recording(tag, self.recording.clone())
    }
    fn commit(&mut self, record: &Record) {
        record.commit();
    }
    fn unit_step(&mut self, unit: EventUnit, applies: bool, value: i32) {
        let v = unit.view;
        self.unit_steps.push([
            unit.id as i32,
            v.unit_type,
            v.hit_points,
            v.flags as i32,
            v.flight_time,
            i32::from(applies),
            value,
        ]);
    }
    fn unit_walk(&mut self, record: WalkRecord) {
        self.unit_steps.commit(&self.recording, record.fields());
    }
    fn rescale(&mut self, what: i32, unit: u32, value: i32, old: u32, new: i32, amount: f32) {
        crate::tech::capture_rec::ee_tech_capture_rescale(&self.recording, what, unit, value, old, new, amount);
    }
    fn units_of_type(&mut self, unit_type: i32, index: i32) -> Vec<u64> {
        crate::units::uu_direct::player_units_of_type(unit_type, index)
    }
    fn classes_in_set(&mut self, set: u32) -> Vec<u64> {
        self.scene.owner().inspect(|w| {
            w.unit_classes()
                .iter()
                .filter(|(_, class)| crate::app::unit_sets::contains_in(w, set as usize, class.fields.mUnitType))
                .map(|(_, class)| class.as_handle())
                .collect()
        })
    }
    fn event_step(&mut self, event: i32, index: usize) -> (usize, Option<EventStep>) {
        self.scene.owner().inspect(|world| world.tech().events.event_step(event, Some(index), None))
    }
    fn class_fields(&mut self, class: u64) -> EeUnitsUnitClassFields {
        self.scene.owner().inspect(|w| w.unit_classes().by_handle(class).map(|c| c.fields).unwrap_or_default())
    }
    type Records = crate::World;
    fn edit_records<R>(&mut self, edit: impl FnOnce(&mut Self::Records) -> R) -> R {
        self.scene.owner().update(edit)
    }
}

/// `EEEvent::Trigger`: runs every effect of event `event` for a player (a given player's own index wins); the last
/// effect's result.
#[cfg(not(test))]
pub fn ee_scenario_ev_trigger<Game: crate::scenario::effect_bindings::EffectBindings>(
    arena: &dyn crate::world::game_hooks::GameWorld,
    view: Option<crate::world::WorldView<'_>>,
    tree: crate::ids::TechTreeId,
    event: i32,
    id: i32,
    unit: Option<crate::ids::UnitId>,
) -> i32 {
    let (actor, first, owner, recording) = arena.inspect(|world| {
        (
            EventActor::from_tree(world, tree, unit),
            world.tech().events.event_step(event, Some(0), None),
            world.shared.clone(),
            world.shared.recording.clone(),
        )
    });
    let mut host = EeScenarioEvGame::<Game> {
        scene: super::world_views::ScenarioContext {
            owner: Some(arena),
            view,
            random: Some(&owner.random),
            recording: Some(&owner.recording),
        },
        owner: owner.clone(),
        game: std::marker::PhantomData,
        recording,
        unit_steps: Default::default(),
    };
    Ev { h: &mut host }.trigger(event, id, actor, first)
}

impl EvTable {
    /// Finish all file callbacks before the caller borrows the destination world.
    pub fn read_files(mut events: ee_base::fs::CppFile, mut effects: ee_base::fs::CppFile) -> (Self, i32) {
        Self::load(&mut events, &mut effects)
    }
    pub fn install_in(self, store: &mut crate::tech::store::TechStore) {
        store.events.install(self);
    }
}

#[cfg(test)]
#[path = "event_tests.rs"]
mod tests;
