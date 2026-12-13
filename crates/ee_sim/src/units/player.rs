//! The player's economy and improvements (`EEPlayer`, EEPlayer.cpp): the members the C++ class kept after the saved
//! record (`EeUnitsPlayerFields`, a record `EEPlayer` derives from: their C++ names and types, so every reader, the
//! classic AI's among them, is unchanged), the queued improvements by unit type as a Rust map the record points to
//! (`mQueued`), and the decisions over them as the C++ bodies in their order over one host ([`PlayerHost`], the
//! C++ `EEPlayerHost`'s operations):
//!
//! - the costs: `CanAffordScaled`, `CanAffordSingleResource` (one resource, or iron and gold together with the
//!   metallurgy power, and the required statistic), `CanAfford`, `CanAffordTechnology`, `CanProduce` (the
//!   population, the teleporter and the hero limits, the cost, a researched producer), `Pay`, `PayImprovement`,
//!   `RefundTechnology`, `RefundImprovement`;
//! - the improvements: `GetImprovementLevel` (the upgrade's level and the queued ones), `CountQueuedImprovements`,
//!   `CanImprove`, `CanBuy`, `IsImprovementMaxed`, `QueueImprovement`, `RemoveQueuedImprovement`,
//!   `AdvanceImprovement`, the queue's erase and move, the portrait's progress, `RepairPointers`' requeue, the tick's
//!   walk (player_tick.rs) and the saved game's entries (player_save.rs's operations answered here).
//!
//! The virtuals the computer player overrides (`ScaleCost`, `TakeResource`, `AddResource`, `CanAfford`,
//! `GetExtraPopulation`, `GetPopulationLimit`, `GetHeroCount`, `PayImprovement`) are host calls, so its overrides run
//! as before; the tech nodes' `GetCost` (the TCST capture's) is called in the original's order and count.
//!
//! Kept: the `+ 0.0001f` of the scaled and improvement costs (none in `Pay`'s), the costs' `long` products wrapping,
//! `CanBuy`'s unsigned compare with the improvement points' maximum where `CanImprove` and `IsImprovementMaxed`
//! compare signed, `PayImprovement`'s gold-and-iron cover without the metallurgy test, `RemoveQueuedImprovement`'s
//! refund at the full cost. Defined where the original was not: a node, class or upgrade missing where the
//! original dereferenced it answers "cannot" (a crash before), the portrait's improvement of an empty queue is 0x10
//! (none) where the original read past it.
//!
//! Determinism: the original's `float` operations in order (no FMA), `(long)` of a float as `cvttss2si`, no random
//! draw; the map in key order (`std::map`'s). No Rust reference to the record or the queue lives across a host call
//! that can reach them (the requeue and the tick take theirs again after each call).

#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;

pub use crate::world::player_fields::{EeUnitsPlayerFields, EeUnitsQueued};

#[cfg(test)]
use crate::units::player_save::EeUnitsPlayerSaved;
use crate::units::player_save::{
    EeUnitsPlayerSaveIo, EE_UNITS_PLAYER_SAVE_READ_ULONG, EE_UNITS_PLAYER_SAVE_WRITE_ULONG,
};
use crate::units::player_stats::EeUnitsPlayerStats;

/// `kTributeFee`
pub const EE_UNITS_PLAYER_TRIBUTE_FEE: f32 = 0.4;
/// `kNoUnitClass`
pub const EE_UNITS_PLAYER_NO_UNIT_CLASS: u32 = 0xffff_ffff;
/// `kTechNone`
pub const EE_UNITS_PLAYER_TECH_NONE: i32 = 100_000;
const GOLD: i32 = 5;
const IRON: i32 = 6;

/// `Reset`'s stores into the record (the queue untouched).
pub fn reset_fields(r: &mut EeUnitsPlayerFields, starting_citizens: i32, mining_limit: i32) {
    r.mConversionFactor = 1.0;
    r.mNumHeroes = 0;
    r.mHeroLimit = 1;
    r.mNumHeroesInProduction = 0;
    r.mTributeFee = EE_UNITS_PLAYER_TRIBUTE_FEE;
    r.mShareBonus = 0;
    r.mPopulationLimitBonus = 0;
    r.mBB44 = false;
    r.mInstantBuild = false;
    r.mJITManufacturing = false;
    r.mLAF0 = 0;
    r.mHealsUnits = false;
    r.mMaxStartingCitizens = starting_citizens;
    r.mMiningLimit = mining_limit;
    r.mAreaConversion = false;
    r.mBehindFirewall = false;
    r.mBB42 = false;
    r.mShiftMode = false;
    r.mLastAcknowledgementTime = 0;
    r.mLastAcknowledgedGroup = 0;
    r.mEarthquakeShaken = false;
    r.mNumTeleporters = 0;
    r.mDamageFrom = [0; 17];
    r.mNumAttacks = 0;
    r.mHackUnitClass = EE_UNITS_PLAYER_NO_UNIT_CLASS;
}

/// One host call's values: the arguments in `i`/`f`, the answers back in them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeUnitsPlayerIo {
    pub i: [i64; 8],
    pub f: [f32; 2],
}

// ---- the host's operations
/// `mTechnologies->Get(i[0])` (the result: the node, 0 none)
pub const EE_UNITS_PLAYER_NODE: i32 = 1;
/// node `i[0]`'s data into `i`: makes a unit, its unit class, the cost resource, the required statistic and value,
/// the kind, the unit classes' count, researched
pub const EE_UNITS_PLAYER_NODE_INFO: i32 = 2;
/// node `i[0]`'s `GetIsAvailable()` (virtual)
pub const EE_UNITS_PLAYER_NODE_AVAILABLE: i32 = 3;
/// node `i[0]`'s `GetUnitClass(i[1])`
pub const EE_UNITS_PLAYER_NODE_UNIT_CLASS: i32 = 4;
/// node `i[0]`'s `GetCost(i[1], i[2], 1.0f)` (virtual; the TCST capture's)
pub const EE_UNITS_PLAYER_NODE_COST: i32 = 5;
/// `ScaleCost(i[0])` (virtual)
pub const EE_UNITS_PLAYER_SCALE_COST: i32 = 6;
/// `gCivPowersManager.HasPower(this, kCivPowerMetallurgy)`
pub const EE_UNITS_PLAYER_METALLURGY: i32 = 7;
/// `TakeResource(i[0], i[1])` (virtual)
pub const EE_UNITS_PLAYER_TAKE: i32 = 8;
/// `AddResource(i[0], i[1])` (virtual)
pub const EE_UNITS_PLAYER_ADD: i32 = 9;
/// `gUnitClassTable[i[0]]` (the result 1 when there is one) into `i`: its technology, weight, population cost,
/// whether it is the teleporter, a hero (its AI kind), whether it has improvements
pub const EE_UNITS_PLAYER_CLASS: i32 = 10;
/// `GetExtraPopulation(i[0])` (virtual)
pub const EE_UNITS_PLAYER_EXTRA_POPULATION: i32 = 11;
/// `GetPopulationLimit(0)` (virtual)
pub const EE_UNITS_PLAYER_POPULATION_LIMIT: i32 = 12;
/// `GetHeroCount(i[0], i[1])` (virtual)
pub const EE_UNITS_PLAYER_HERO_COUNT: i32 = 13;
/// `CanAfford(node i[0], i[1], i[2])` (virtual)
pub const EE_UNITS_PLAYER_CAN_AFFORD: i32 = 15;
/// the reason text `i[1]` (1 the maximum built, 2 the hero limit, 3 the population limit, 4 the construction's
/// resources, 5 the research's, 6 the improvements' maximum) into the `UWideString*` `i[0]`
pub const EE_UNITS_PLAYER_REASON: i32 = 16;
/// `mSavedGroups.Lower(i[0], i[1])`
pub const EE_UNITS_PLAYER_STATS_LOWER: i32 = 17;
/// unit type `i[0]`'s upgrade and class for improvement `i[1]` (the result 1 when the upgrade is there): `i` its
/// `CanUpgrade`, `GetCost(i[1])`, `mTotalCost`, its level, the table's maximum level, the world's improvement
/// points' maximum; `f` the step factor (0 for improvement 12 or without a table) and the cost factor
pub const EE_UNITS_PLAYER_IMPROVEMENT: i32 = 18;
/// unit type `i[0]`'s upgrade's `GetCost(i[1])`
pub const EE_UNITS_PLAYER_IMPROVEMENT_COST: i32 = 19;
/// unit type `i[0]`'s upgrade's level of improvement `i[1]` (the result 1 when the upgrade is there; the level in
/// `i[0]`)
pub const EE_UNITS_PLAYER_LEVEL: i32 = 20;
/// improvement `i[0]`'s time (`(long)` of the world table's `GetLongValue2` when `i[1]`, else `GetLongValue`)
pub const EE_UNITS_PLAYER_IMPROVEMENT_TIME: i32 = 21;
/// whether the player is the local player
pub const EE_UNITS_PLAYER_IS_LOCAL: i32 = 22;
/// `gUserInterface->UpdateJITManufacturing()`
pub const EE_UNITS_PLAYER_UPDATE_JIT: i32 = 23;
/// `PayImprovement(gUnitClassTable[i[0]], i[1])` (virtual)
pub const EE_UNITS_PLAYER_PAY_IMPROVEMENT: i32 = 24;

const REASON_MAXIMUM_BUILT: i64 = 1;
const REASON_HERO_LIMIT: i64 = 2;
const REASON_POPULATION: i64 = 3;
const REASON_CONSTRUCTION: i64 = 4;
const REASON_RESEARCH: i64 = 5;
const REASON_IMPROVEMENTS: i64 = 6;

/// The player's C++ side: one call per operation.
pub trait PlayerHost {
    /// Scenario games ignore the normal hero cap.
    fn is_scenario_game(&self) -> bool {
        crate::world::view::world_options(false).mIsScenarioGame
    }

    fn call(&mut self, op: i32, io: &mut EeUnitsPlayerIo) -> i64;

    fn ask(&mut self, op: i32, args: &[i64]) -> i64 {
        let mut io = EeUnitsPlayerIo::default();
        io.i[..args.len()].copy_from_slice(args);
        self.call(op, &mut io)
    }
    fn info(&mut self, op: i32, args: &[i64]) -> (i64, EeUnitsPlayerIo) {
        let mut io = EeUnitsPlayerIo::default();
        io.i[..args.len()].copy_from_slice(args);
        (self.call(op, &mut io), io)
    }
    /// Snapshot of unit `unit` for player bookkeeping (`EE_UNITS_PLAYER_UNIT_INFO`).
    fn unit_info(&mut self, _unit: u64) -> crate::units::player_units::EeUnitsPlayerUnit {
        crate::units::player_units::EeUnitsPlayerUnit::default()
    }
    /// Resolve one link and its bookkeeping record. The next link must be read
    /// after any intervening callback that could change the owner's unit list.
    fn next_unit_info(&mut self, previous: i64) -> Option<(i64, crate::units::player_units::EeUnitsPlayerUnit)> {
        let unit = self.ask(crate::units::player_units::EE_UNITS_PLAYER_NEXT_UNIT, &[previous]);
        (unit != 0).then(|| (unit, self.unit_info(unit as u64)))
    }
    /// Moves patrol goals referencing any group in `old` onto `town`'s patrol group and dereferences `old` (through
    /// the host's own operations; the default was an empty body that dropped the move for any host not overriding it).
    fn town_repatrol(&mut self, town: i64, old: &[i64]) {
        let mut call = |op: i32, io: &mut EeUnitsPlayerIo| self.call(op, io);
        crate::units::player_split_more::town_repatrol(town, old, &mut call);
    }
}

/// `(long)` of a float: `cvttss2si` (the integer indefinite, `c_long::MIN`, for NaN and out of range).
pub fn trunc_long(v: f32) -> i32 {
    let min = i32::MIN as f32;
    if v.is_nan() || v < min || v >= -min {
        i32::MIN
    } else {
        v as i32
    }
}

/// A node's data (`EE_UNITS_PLAYER_NODE_INFO`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Node {
    makes_unit: bool,
    pub(crate) unit_class: i64,
    cost_resource: i32,
    required_statistic: i32,
    required_value: i32,
    pub(crate) kind: i32,
    unit_classes: i64,
    researched: bool,
}

/// A unit class (`EE_UNITS_PLAYER_CLASS`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Class {
    tech: i32,
    weight: i64,
    population: i32,
    teleporter: bool,
    pub(crate) hero: bool,
    improvements: bool,
}

/// An improvement's numbers (`EE_UNITS_PLAYER_IMPROVEMENT`).
#[derive(Clone, Copy, Debug, Default)]
struct Improvement {
    can_upgrade: bool,
    cost: i32,
    total: i32,
    level: i32,
    max_level: i32,
    points_max: i32,
    step: f32,
    factor: f32,
}

/// Backing storage for [`Player`]'s saved/fields/stats records.
pub enum PlayerBacking<'a> {
    /// Live `World`-owned player looked up by handle in short `with_world` / `with_world_mut` windows.
    World(u64),
    /// Unit-test backing over owned `RefCell` records (safe even when a mock host mutates `saved` during `call`).
    #[cfg(test)]
    Test {
        saved: std::rc::Rc<std::cell::RefCell<EeUnitsPlayerSaved>>,
        fields: std::rc::Rc<std::cell::RefCell<EeUnitsPlayerFields>>,
        stats: Option<&'a EeUnitsPlayerStats>,
    },
    #[cfg(not(test))]
    #[doc(hidden)]
    _Marker(std::marker::PhantomData<&'a ()>),
}

/// The decisions over the host and the player's records.
pub struct Player<'a, H: PlayerHost + ?Sized> {
    pub h: &'a mut H,
    pub backing: PlayerBacking<'a>,
}

impl<'a, H: PlayerHost + ?Sized> Player<'a, H> {
    fn cap(&mut self, resource: i32) -> i32 {
        usize::try_from(resource).ok().and_then(|r| self.saved_ref(|s| s.mResourceCaps.get(r).copied())).unwrap_or(0)
    }
    pub(crate) fn fields_ref<R>(&mut self, f: impl FnOnce(&EeUnitsPlayerFields) -> R) -> R {
        match &self.backing {
            PlayerBacking::World(handle) => {
                with_player(*handle, |pl| f(&pl.fields)).expect("player: player handle not in World")
            }
            #[cfg(test)]
            PlayerBacking::Test { fields, .. } => f(&fields.borrow()),
            #[cfg(not(test))]
            PlayerBacking::_Marker(_) => unreachable!(),
        }
    }
    fn queued_ref<R>(&mut self, f: impl FnOnce(&EeUnitsQueued) -> R) -> R {
        self.fields_ref(|fl| f(&fl.mQueued))
    }
    fn queued_mut<R>(&mut self, f: impl FnOnce(&mut EeUnitsQueued) -> R) -> R {
        self.fields_mut(|fl| f(&mut fl.mQueued))
    }
    fn stats_last(&mut self, series: usize) -> u32 {
        match &self.backing {
            PlayerBacking::World(handle) => with_player(*handle, |pl| pl.stats_store.last(series)).unwrap_or(0),
            #[cfg(test)]
            PlayerBacking::Test { stats, .. } => stats.map_or(0, |s| s.last(series)),
            #[cfg(not(test))]
            PlayerBacking::_Marker(_) => 0,
        }
    }

    pub(crate) fn node(&mut self, tech: i32) -> i64 {
        self.h.ask(EE_UNITS_PLAYER_NODE, &[tech as i64])
    }
    pub(crate) fn node_info(&mut self, node: i64) -> Node {
        let (_, io) = self.h.info(EE_UNITS_PLAYER_NODE_INFO, &[node]);
        Node {
            makes_unit: io.i[0] != 0,
            unit_class: io.i[1],
            cost_resource: io.i[2] as i32,
            required_statistic: io.i[3] as i32,
            required_value: io.i[4] as i32,
            kind: io.i[5] as i32,
            unit_classes: io.i[6],
            researched: io.i[7] != 0,
        }
    }
    pub(crate) fn class(&mut self, unit_type: i64) -> Option<Class> {
        let (found, io) = self.h.info(EE_UNITS_PLAYER_CLASS, &[unit_type]);
        (found != 0).then_some(Class {
            tech: io.i[0] as i32,
            weight: io.i[1],
            population: io.i[2] as i32,
            teleporter: io.i[3] != 0,
            hero: io.i[4] != 0,
            improvements: io.i[5] != 0,
        })
    }
    fn improvement(&mut self, unit_type: u32, improvement: i32) -> Option<Improvement> {
        let (found, io) = self.h.info(EE_UNITS_PLAYER_IMPROVEMENT, &[unit_type as i64, improvement as i64]);
        (found != 0).then_some(Improvement {
            can_upgrade: io.i[0] != 0,
            cost: io.i[1] as i32,
            total: io.i[2] as i32,
            level: io.i[3] as i32,
            max_level: io.i[4] as i32,
            points_max: io.i[5] as i32,
            step: io.f[0],
            factor: io.f[1],
        })
    }
    fn cost(&mut self, node: i64, resource: i32, unit_class: i32) -> i32 {
        self.h.ask(EE_UNITS_PLAYER_NODE_COST, &[node, resource as i64, unit_class as i64]) as i32
    }
    fn scale_cost(&mut self, cost: i32) -> i32 {
        self.h.ask(EE_UNITS_PLAYER_SCALE_COST, &[cost as i64]) as i32
    }
    fn metallurgy(&mut self) -> bool {
        self.h.ask(EE_UNITS_PLAYER_METALLURGY, &[]) != 0
    }
    fn take(&mut self, resource: i32, amount: i32) {
        self.h.ask(EE_UNITS_PLAYER_TAKE, &[resource as i64, amount as i64]);
    }
    fn add(&mut self, resource: i32, amount: i32) {
        self.h.ask(EE_UNITS_PLAYER_ADD, &[resource as i64, amount as i64]);
    }
    fn reason(&mut self, reason: i64, kind: i64) {
        if reason != 0 {
            self.h.ask(EE_UNITS_PLAYER_REASON, &[reason, kind]);
        }
    }
    fn tech_of(&mut self, unit_type: i64) -> (Option<Class>, i32) {
        let class = self.class(unit_type);
        let tech = class.map_or(EE_UNITS_PLAYER_TECH_NONE, |c| c.tech);
        (class, tech)
    }

    /// `ScaleCost((long)(GetCost(r) * scale + 0.0001f)) * count`
    fn scaled_cost(&mut self, node: i64, resource: i32, unit_class: i32, scale: f32, count: i32) -> i32 {
        let cost = self.cost(node, resource, unit_class) as f32 * scale + 0.0001;
        self.scale_cost(trunc_long(cost)).wrapping_mul(count)
    }

    /// `CanAffordScaled`: every resource covers its scaled cost (with metallurgy iron and gold together).
    pub fn can_afford_scaled(&mut self, node: i64, unit_class: i32, scale: f32, count: i32) -> bool {
        if node == 0 {
            return false;
        }
        let mut result = true;
        let mut i: i32 = 2;
        while i < 7 && result {
            let amount = self.cap(i);
            result = amount >= self.scaled_cost(node, i, unit_class, scale, count);
            if !result && (i == 6 || i == 5) && self.metallurgy() {
                let cost = self
                    .scaled_cost(node, IRON, unit_class, scale, count)
                    .wrapping_add(self.scaled_cost(node, GOLD, unit_class, scale, count));
                if self.cap(IRON).wrapping_add(self.cap(GOLD)) >= cost {
                    result = true;
                }
            }
            i += 1;
        }
        result
    }

    /// `CanAffordSingleResource`: the node's cost resource alone (or any one of the five, or iron and gold together
    /// with metallurgy) covers the cost, and the required statistic is reached.
    pub fn can_afford_single(&mut self, node: i64, unit_class: i32, count: i32) -> bool {
        if node == 0 {
            return false;
        }
        let n = self.node_info(node);
        let mut result = false;
        if n.cost_resource == 0 || n.required_value == 0 {
            return false;
        }
        if n.cost_resource != 1 && {
            let have = self.cap(n.cost_resource);
            let cost = self.cost(node, n.cost_resource, unit_class);
            have >= self.scale_cost(cost).wrapping_mul(count)
        } {
            result = true;
        } else {
            let mut i: i32 = 2;
            while i < 7 && !result {
                let amount = self.cap(i);
                let cost = self.cost(node, i, unit_class);
                result = amount >= self.scale_cost(cost).wrapping_mul(count);
                if !result && (i == 6 || i == 5) && self.metallurgy() {
                    let iron = self.cost(node, IRON, unit_class) as f32 + 0.0001;
                    let iron = self.scale_cost(trunc_long(iron)).wrapping_mul(count);
                    let gold = self.cost(node, GOLD, unit_class) as f32 + 0.0001;
                    let cost = iron.wrapping_add(self.scale_cost(trunc_long(gold)).wrapping_mul(count));
                    if self.cap(IRON).wrapping_add(self.cap(GOLD)) >= cost {
                        result = true;
                    }
                }
                i += 1;
            }
        }
        if result {
            let last = usize::try_from(n.required_statistic).map_or(0, |s| self.stats_last(s));
            if last < n.required_value as u32 {
                result = false;
            }
        }
        result
    }

    /// `EEPlayer::CanAfford`: the scaled cost at 1, else a single resource.
    pub fn can_afford(&mut self, node: i64, unit_type: i32, count: i32) -> bool {
        self.can_afford_scaled(node, unit_type, 1.0, count) || self.can_afford_single(node, unit_type, count)
    }

    /// `CanAffordTechnology`
    pub fn can_afford_technology(&mut self, tech: i32, scale: f32, reason: i64) -> bool {
        let node = self.node(tech);
        let result = self.can_afford_scaled(node, 0, scale, 1);
        if !result {
            self.reason(reason, REASON_CONSTRUCTION);
        }
        result
    }

    /// `EEPlayer::CanProduce`: an available node; a unit within the population limit (the computer player's extra),
    /// one teleporter, the hero limit by `wonder_mode`; the cost when `check_cost` (the virtual `CanAfford`); a
    /// researched unit class to make it.
    pub fn can_produce(
        &mut self,
        tech: i32,
        unit_class: i32,
        count: i32,
        check_cost: bool,
        wonder_mode: i32,
        reason: i64,
    ) -> bool {
        let node = self.node(tech);
        if node == 0 || self.h.ask(EE_UNITS_PLAYER_NODE_AVAILABLE, &[node]) == 0 {
            return false;
        }
        let n = self.node_info(node);
        let mut allowed = true;
        if n.makes_unit {
            if let Some(class) = self.class(n.unit_class) {
                let fits = class.weight == 0
                    || {
                        let need = class.population.wrapping_add(self.saved_ref(|s| s.mPopulationCount));
                        let extra = self.h.ask(EE_UNITS_PLAYER_EXTRA_POPULATION, &[n.unit_class]) as i32;
                        need <= extra.wrapping_add(self.h.ask(EE_UNITS_PLAYER_POPULATION_LIMIT, &[]) as i32)
                    }
                    || (self.saved_ref(|s| s.mPopulationCount)
                        == (self.h.ask(EE_UNITS_PLAYER_POPULATION_LIMIT, &[]) as i32).wrapping_sub(1)
                        && {
                            let need = class.population.wrapping_add(self.saved_ref(|s| s.mPopulationCount));
                            let extra = self.h.ask(EE_UNITS_PLAYER_EXTRA_POPULATION, &[n.unit_class]) as i32;
                            need <= extra.wrapping_add(self.h.ask(EE_UNITS_PLAYER_POPULATION_LIMIT, &[]) as i32)
                        });
                if fits {
                    if class.teleporter {
                        allowed = self.fields_ref(|f| f.mNumTeleporters) < 1;
                        if !allowed {
                            self.reason(reason, REASON_MAXIMUM_BUILT);
                        }
                    }
                    if allowed && class.hero && !self.h.is_scenario_game() && wonder_mode != 0 {
                        let heroes = |me: &mut Self, a: bool, b: bool| {
                            me.h.ask(EE_UNITS_PLAYER_HERO_COUNT, &[i64::from(a), i64::from(b)]) as i32
                        };
                        match wonder_mode {
                            3 => allowed = heroes(self, true, true) < self.fields_ref(|f| f.mHeroLimit),
                            1 => allowed = heroes(self, false, true) < self.fields_ref(|f| f.mHeroLimit),
                            2 => allowed = heroes(self, true, false) < self.fields_ref(|f| f.mHeroLimit),
                            _ => {}
                        }
                        if !allowed {
                            self.reason(reason, REASON_HERO_LIMIT);
                        }
                    }
                } else {
                    allowed = false;
                    self.reason(reason, REASON_POPULATION);
                }
            }
        }
        if check_cost && allowed {
            allowed = self.h.ask(EE_UNITS_PLAYER_CAN_AFFORD, &[node, unit_class as i64, count as i64]) != 0;
            if !allowed {
                self.reason(reason, if n.makes_unit { REASON_CONSTRUCTION } else { REASON_RESEARCH });
            }
        }
        if allowed {
            allowed = n.unit_classes > 0;
            let mut i = n.unit_classes - 1;
            while i >= 0 && !allowed {
                let unit_type = self.h.ask(EE_UNITS_PLAYER_NODE_UNIT_CLASS, &[node, i]);
                let (_, tech) = self.tech_of(unit_type);
                let producer = self.node(tech);
                allowed = producer != 0 && self.node_info(producer).researched;
                i -= 1;
            }
        }
        allowed
    }

    /// `TakeResource` of iron and gold for `cost`, the larger of the two paying what the other cannot.
    fn take_gold_and_iron(&mut self, cost: i32) {
        if self.cap(GOLD) >= self.cap(IRON) {
            let iron = self.cap(IRON);
            self.take(GOLD, cost.wrapping_sub(iron));
            let iron = self.cap(IRON);
            self.take(IRON, iron);
        } else {
            let gold = self.cap(GOLD);
            self.take(IRON, cost.wrapping_sub(gold));
            let gold = self.cap(GOLD);
            self.take(GOLD, gold);
        }
    }

    /// `ScaleCost((long)(GetCost(r) * fraction))` (`Pay`'s: no `+ 0.0001f`)
    fn pay_cost(&mut self, node: i64, resource: i32, unit_type: i32, fraction: f32) -> i32 {
        let cost = self.cost(node, resource, unit_type) as f32 * fraction;
        self.scale_cost(trunc_long(cost))
    }

    /// `EEPlayer::Pay`: a single resource's cost when it can be paid so (and the required statistic lowered), else
    /// each resource's, iron and gold covering each other with metallurgy.
    pub fn pay(&mut self, node: i64, unit_type: i32, fraction: f32) {
        if node == 0 {
            return;
        }
        if self.can_afford_single(node, unit_type, 1) {
            let n = self.node_info(node);
            if n.cost_resource == 1 {
                for i in 2..7 {
                    let cost = self.pay_cost(node, i, unit_type, fraction);
                    if self.cap(i) >= cost {
                        self.take(i, cost);
                        break;
                    }
                }
            } else {
                let cost = self.pay_cost(node, n.cost_resource, unit_type, fraction);
                let resource = n.cost_resource;
                if cost > self.cap(resource) {
                    if (resource == 5 || resource == 6)
                        && self.cap(GOLD).wrapping_add(self.cap(IRON)) >= cost
                        && self.metallurgy()
                    {
                        self.take_gold_and_iron(cost);
                    }
                } else {
                    self.take(resource, cost);
                }
            }
            self.h.ask(EE_UNITS_PLAYER_STATS_LOWER, &[n.required_statistic as i64, n.required_value as i64]);
            return;
        }
        let mut insufficient = false;
        let mut only_interchangeable = true;
        for i in 2..7 {
            let cost = self.pay_cost(node, i, unit_type, fraction);
            if cost <= self.cap(i) {
                continue;
            }
            insufficient = true;
            if i != 6 && i != 5 {
                only_interchangeable = false;
                break;
            }
        }
        if insufficient {
            if only_interchangeable && self.metallurgy() {
                let gold = self.pay_cost(node, GOLD, unit_type, fraction);
                let iron = self.pay_cost(node, IRON, unit_type, fraction);
                let cost = gold.wrapping_add(iron);
                if self.cap(GOLD).wrapping_add(self.cap(IRON)) >= cost {
                    self.take_gold_and_iron(cost);
                    for i in 2..7 {
                        if i != 5 && i != 6 {
                            let other = self.pay_cost(node, i, unit_type, fraction);
                            self.take(i, other);
                        }
                    }
                }
            }
        } else {
            for i in 2..7 {
                let cost = self.pay_cost(node, i, unit_type, fraction);
                if cost > self.cap(i) {
                    return;
                }
                self.take(i, cost);
            }
        }
    }

    /// `RefundTechnology`: each resource's cost times `fraction` added back.
    pub fn refund_technology(&mut self, node: i64, unit_type: i32, fraction: f32) {
        for i in 2..7 {
            let cost = self.cost(node, i, unit_type);
            let amount = trunc_long(self.scale_cost(cost) as f32 * fraction);
            self.add(i, amount);
        }
    }

    /// The node and the cost scale of unit type `unit_type`'s improvement at its queued level (`PayImprovement`'s
    /// and `RefundImprovement`'s start), or None.
    fn improvement_scale(&mut self, unit_type: u32, improvement: i32) -> Option<(i64, f32)> {
        let (class, tech) = self.tech_of(unit_type as i64);
        if class.is_none() || tech == EE_UNITS_PLAYER_TECH_NONE {
            return None;
        }
        let node = self.node(tech);
        if node == 0 || !class.is_some_and(|c| c.improvements) {
            return None;
        }
        let factor = self.improvement(unit_type, improvement).map_or(0.0, |i| i.factor);
        Some((node, factor * self.level(unit_type, improvement) as f32))
    }

    /// `ScaleCost((long)(GetCost(r, 0) * scale + 0.0001f))`
    fn improvement_cost(&mut self, node: i64, resource: i32, scale: f32) -> i32 {
        let cost = self.cost(node, resource, 0) as f32 * scale + 0.0001;
        self.scale_cost(trunc_long(cost))
    }

    /// `EEPlayer::PayImprovement`: each resource's cost at the queued level; a short gold or iron paid by the other.
    pub fn pay_improvement(&mut self, unit_type: u32, improvement: i32) {
        let Some((node, scale)) = self.improvement_scale(unit_type, improvement) else { return };
        for i in 2..7 {
            let cost = self.improvement_cost(node, i, scale);
            if self.cap(i).wrapping_sub(cost) < 0 {
                if i == 6 {
                    let iron = self.cap(IRON);
                    self.take(GOLD, cost.wrapping_sub(iron));
                    let iron = self.cap(IRON);
                    self.take(i, iron);
                } else if i == 5 {
                    let gold = self.cap(GOLD);
                    self.take(IRON, cost.wrapping_sub(gold));
                    let gold = self.cap(GOLD);
                    self.take(i, gold);
                }
            } else {
                self.take(i, cost);
            }
        }
    }

    /// `RefundImprovement`: each resource's cost at the queued level times `fraction` added back.
    pub fn refund_improvement(&mut self, unit_type: u32, improvement: i32, fraction: f32) {
        let Some((node, scale)) = self.improvement_scale(unit_type, improvement) else { return };
        for i in 2..7 {
            let cost = trunc_long(self.cost(node, i, 0) as f32 * scale + 0.0001);
            let amount = trunc_long(self.scale_cost(cost) as f32 * fraction);
            self.add(i, amount);
        }
    }

    // ---- the improvements
    /// The upgrade's level of an improvement (None without an upgrade).
    fn upgrade_level(&mut self, unit_type: u32, improvement: i32) -> Option<i32> {
        let (found, io) = self.h.info(EE_UNITS_PLAYER_LEVEL, &[unit_type as i64, improvement as i64]);
        (found != 0).then_some(io.i[0] as i32)
    }

    /// `GetImprovementLevel`: the upgrade's level plus the queued ones (-1 without an upgrade).
    pub fn level(&mut self, unit_type: u32, improvement: i32) -> i32 {
        let Some(level) = self.upgrade_level(unit_type, improvement) else { return -1 };
        let queued = self.queued_ref(|q| {
            q.map.get(&unit_type).map_or(0, |e| e.1.iter().filter(|&&x| x == improvement as u32).count())
        });
        level.wrapping_add(queued as i32)
    }

    /// `CountQueuedImprovements`: the queued ones past the first.
    pub fn count_queued(&mut self, unit_type: u32, improvement: i32) -> i32 {
        if self.upgrade_level(unit_type, improvement).is_none() {
            return 0;
        }
        self.queued_ref(|q| {
            q.map.get(&unit_type).map_or(0, |e| e.1.iter().skip(1).filter(|&&x| x == improvement as u32).count()) as i32
        })
    }

    /// The improvement points of the upgrade and its queue (`mTotalCost` plus each queued improvement's cost).
    fn points(&mut self, unit_type: u32, total: i32) -> i32 {
        let queue = self.queued_ref(|q| q.map.get(&unit_type).map(|e| e.1.clone()).unwrap_or_default());
        let mut points = total;
        for x in queue {
            points =
                points.wrapping_add(self.h.ask(EE_UNITS_PLAYER_IMPROVEMENT_COST, &[unit_type as i64, x as i64]) as i32);
        }
        points
    }

    /// `CanImprove`: allowed, upgradable, within the improvement points and the maximum level (the queue not counted).
    pub fn can_improve(&mut self, unit_type: u32, improvement: i32) -> bool {
        let (class, tech) = self.tech_of(unit_type as i64);
        if class.is_none() || tech == EE_UNITS_PLAYER_TECH_NONE {
            return false;
        }
        let Some(i) = self.improvement(unit_type, improvement) else { return false };
        i.step > 0.0 && i.can_upgrade && i.cost.wrapping_add(i.total) <= i.points_max && i.level <= i.max_level
    }

    /// `CanBuy`: as `CanImprove` with the queue counted (unsigned), then the cost at the queued level affordable.
    pub fn can_buy(&mut self, unit_type: u32, improvement: i32, reason: i64) -> bool {
        let (class, tech) = self.tech_of(unit_type as i64);
        if class.is_none() || tech == EE_UNITS_PLAYER_TECH_NONE {
            return false;
        }
        let Some(i) = self.improvement(unit_type, improvement) else { return false };
        if !(i.step > 0.0 && i.can_upgrade) {
            return false;
        }
        let points = self.points(unit_type, i.total);
        if (i.cost.wrapping_add(points) as u32) <= i.points_max as u32
            && self.level(unit_type, improvement) <= i.max_level
        {
            let level = self.level(unit_type, improvement);
            return self.can_afford_technology(tech, level as f32 * i.factor, reason);
        }
        self.reason(reason, REASON_IMPROVEMENTS);
        false
    }

    /// `IsImprovementMaxed`: past the improvement points or the maximum level with the queue counted.
    pub fn is_improvement_maxed(&mut self, unit_type: u32, improvement: i32) -> bool {
        let (class, tech) = self.tech_of(unit_type as i64);
        if class.is_none() || tech == EE_UNITS_PLAYER_TECH_NONE {
            return true;
        }
        let Some(i) = self.improvement(unit_type, improvement) else { return true };
        let points = self.points(unit_type, i.total);
        !(i.cost.wrapping_add(points) <= i.points_max && self.level(unit_type, improvement) <= i.max_level)
    }

    /// `QueueImprovement`: when it can be bought, paid (unless already) and queued at the back or the front.
    pub fn queue_improvement(&mut self, unit_type: u32, improvement: u32, front: bool, paid: bool) {
        if self.class(unit_type as i64).is_none() || !self.can_buy(unit_type, improvement as i32, 0) {
            return;
        }
        if !paid {
            self.h.ask(EE_UNITS_PLAYER_PAY_IMPROVEMENT, &[unit_type as i64, improvement as i64]);
        }
        self.queued_mut(|q| {
            let list = &mut q.entry(unit_type).1;
            if front {
                list.insert(0, improvement);
            } else {
                list.push(improvement);
            }
        });
    }

    /// `RemoveQueuedImprovement`: the first queued `improvement` (past the running one with `not_running`) dropped and
    /// refunded; the timer stopped when it was the running one, the entry erased when empty.
    pub fn remove_queued(&mut self, unit_type: u32, improvement: i32, not_running: bool) {
        let Some(at) = self.queued_mut(|q| {
            let entry = q.map.get_mut(&unit_type)?;
            let skip = usize::from(not_running);
            let at = entry.1.iter().skip(skip).position(|&x| x == improvement as u32).map(|p| p + skip)?;
            entry.1.remove(at);
            Some(at)
        }) else {
            return;
        };
        self.refund_improvement(unit_type, improvement, 1.0);
        self.queued_mut(|q| {
            let entry = q.entry(unit_type);
            if at == 0 {
                entry.0 = 0.0;
            }
            if entry.1.is_empty() {
                q.map.remove(&unit_type);
            }
        });
    }

    /// `AdvanceImprovement`: the queue's first improvement started when it can be done (instantly with instant build,
    /// else the world's time for its level); true when the queue is empty.
    pub fn advance(&mut self, unit_type: u32) -> bool {
        let Some(first) = self.queued_ref(|q| q.map.get(&unit_type).map(|e| e.1.first().copied())) else {
            return false;
        };
        let Some(improvement) = first.filter(|_| self.class(unit_type as i64).is_some()) else { return true };
        if !self.can_improve(unit_type, improvement as i32) {
            return false;
        }
        let time = if self.fields_ref(|f| f.mInstantBuild) {
            1.0
        } else {
            let second = self.upgrade_level(unit_type, improvement as i32) != Some(1);
            self.h.ask(EE_UNITS_PLAYER_IMPROVEMENT_TIME, &[improvement as i64, i64::from(second)]) as i32 as f32
        };
        self.queued_mut(|q| q.entry(unit_type).0 = time);
        if self.h.ask(EE_UNITS_PLAYER_IS_LOCAL, &[]) != 0 {
            self.h.ask(EE_UNITS_PLAYER_UPDATE_JIT, &[]);
        }
        false
    }

    /// `RepairPointers`' requeue: each entry's improvements queued again (already paid), an entry left empty erased.
    pub fn requeue(&mut self) {
        let keys: Vec<u32> = self.queued_mut(|q| q.map.keys().copied().collect());
        for key in keys {
            let Some(list) = self.queued_mut(|q| q.map.get_mut(&key).map(|e| std::mem::take(&mut e.1))) else {
                continue;
            };
            for improvement in list {
                self.queue_improvement(key, improvement, false, true);
            }
            self.queued_mut(|q| {
                if q.map.get(&key).is_some_and(|e| e.1.is_empty()) {
                    q.map.remove(&key);
                }
            });
        }
    }
}

// ---- the saved game's queue (player_save.rs's QUEUED operations) and the tick's walk
/// `FSLoadVector<unsigned long>` into `list`: the size, then each element read into the last one's value.
pub fn load_list<F: FnMut(i32, &mut EeUnitsPlayerSaveIo) -> i32>(list: &mut Vec<u32>, mut prim: F) -> i32 {
    let mut io = EeUnitsPlayerSaveIo::default();
    let mut result = prim(EE_UNITS_PLAYER_SAVE_READ_ULONG, &mut io);
    let size = io.i as u32;
    let mut element = EeUnitsPlayerSaveIo::default();
    for _ in 0..size {
        result = prim(EE_UNITS_PLAYER_SAVE_READ_ULONG, &mut element);
        list.push(element.i as u32);
    }
    result
}

/// `FSSaveVector<unsigned long>`: the size, then each element until a write fails.
pub fn save_list<F: FnMut(i32, &mut EeUnitsPlayerSaveIo) -> i32>(list: &[u32], mut prim: F) -> i32 {
    let mut result =
        prim(EE_UNITS_PLAYER_SAVE_WRITE_ULONG, &mut EeUnitsPlayerSaveIo { i: list.len() as i64, ..Default::default() });
    for &x in list {
        if result != 0 {
            break;
        }
        result = prim(EE_UNITS_PLAYER_SAVE_WRITE_ULONG, &mut EeUnitsPlayerSaveIo { i: x as i64, ..Default::default() });
    }
    result
}

// ---- the C ABI
/// Opaque player handle passed to [`EeUnitsPlayerFn`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerHostCtx(pub usize);

/// The host: `(player, op, io) -> the answer`.
pub type EeUnitsPlayerFn = fn(PlayerHostCtx, i32, &mut EeUnitsPlayerIo) -> i64;

/// The C++ player host (`EEPlayerHost`, EEPlayer.cpp), registered by the players' constructors: [`refs_of`]'s.
static PLAYER_HOST: std::sync::OnceLock<EeUnitsPlayerFn> = std::sync::OnceLock::new();

/// Registers the C++ player host (EEPlayer's constructors).
pub fn ee_units_player_set_host(host: EeUnitsPlayerFn) {
    let _ = PLAYER_HOST.set(host);
}

/// Runs `f` on a live `World`-owned `Player` handle (placed or unplaced).
#[track_caller]
pub fn with_player<R>(player: u64, f: impl FnOnce(&crate::world::player::Player) -> R) -> Option<R> {
    if player == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| w.player_by_handle(player).map(f))
}

/// Runs `f` mutably on a live `World`-owned `Player` handle (placed or unplaced).
#[track_caller]
pub fn with_player_mut<R>(player: u64, f: impl FnOnce(&mut crate::world::player::Player) -> R) -> Option<R> {
    if player == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| w.player_by_handle_mut(player).map(f))
}

/// `EEPlayerRefs(player)`: the player, the registered host and its statistics' series (None before a player was made).
pub fn refs_of(player: u64) -> Option<EeUnitsPlayerRefs> {
    let host = PLAYER_HOST.get().copied()?;
    let stats = with_player(player, |pl| pl.statistics.mStats.as_ptr().cast_const()).unwrap_or(std::ptr::null());
    Some(EeUnitsPlayerRefs { player: player as usize as *mut c_void, host, stats })
}

/// `EEPlayerRefs(player)` for the C++ (ee/EEPlayer.h's inline constructor; player/tech round 13: was EEPlayer.cpp's):
/// [`refs_of`] of a made player.
pub fn ee_units_player_refs(player: *const c_void) -> EeUnitsPlayerRefs {
    refs_of(player as usize as u64).expect("EEPlayerRefs before any player was made")
}

/// What a call needs: the player (the host's context), the host and the statistics.
#[derive(Clone, Copy)]
pub struct EeUnitsPlayerRefs {
    pub player: *mut c_void,
    pub host: EeUnitsPlayerFn,
    pub stats: *const EeUnitsPlayerStats,
}

pub(crate) struct FnHost {
    player: *mut c_void,
    f: EeUnitsPlayerFn,
    /// the player's statistics (its refs' `stats`: EEPlayer's virtuals in Rust, player_native.rs)
    stats: *const EeUnitsPlayerStats,
}

impl PlayerHost for FnHost {
    fn unit_info(&mut self, unit: u64) -> crate::units::player_units::EeUnitsPlayerUnit {
        if !crate::world::game_hooks::is_installed() {
            return crate::units::player_units::EeUnitsPlayerUnit::default();
        }
        crate::world::game_hooks::with_world(|world| crate::units::player_views::unit_info(world, unit))
    }

    fn next_unit_info(&mut self, previous: i64) -> Option<(i64, crate::units::player_units::EeUnitsPlayerUnit)> {
        if !crate::world::game_hooks::is_installed() {
            return None;
        }
        crate::world::game_hooks::with_world(|world| {
            crate::units::player_units::next_unit_info_in(world, self.player as u64, previous as u64)
        })
    }

    fn call(&mut self, op: i32, io: &mut EeUnitsPlayerIo) -> i64 {
        #[cfg_attr(test, allow(unused_variables))]
        let (player, f, stats) = (self.player, self.f, self.stats);
        let direct = |op: i32, io: &mut EeUnitsPlayerIo| -> Option<i64> {
            if let Some(v) = crate::units::player_views::answer(player as u64, op, io) {
                return Some(v);
            }
            #[cfg(not(test))]
            if let Some(v) = crate::units::player_native::player(op, player as u64, io, (f, stats as usize)) {
                return Some(v);
            }
            None
        };
        if let Some(v) = direct(op, io) {
            return v;
        }
        let mut call = |op: i32, io: &mut EeUnitsPlayerIo| {
            direct(op, io)
                .or_else(|| crate::units::player_lists::answer_player(player as u64, op, &io.i))
                .unwrap_or_else(|| f(PlayerHostCtx(player as usize), op, io))
        };
        // the compound operations as the C++'s one-statement ones (player_split.rs, player_split_more.rs)
        if let Some(v) = crate::units::player_split::split(op, io, &mut call) {
            return v;
        }
        if let Some(v) = crate::units::player_split_more::split(op, io, &mut call) {
            return v;
        }
        call(op, io)
    }
}

/// Runs `body` over the player of `r`.
pub(crate) fn with_ref<R>(r: &EeUnitsPlayerRefs, body: impl FnOnce(&mut Player<FnHost>) -> R) -> R {
    let mut h = FnHost { player: r.player, f: r.host, stats: r.stats };
    body(&mut Player { h: &mut h, backing: PlayerBacking::World(r.player as usize as u64) })
}

/// `RepairPointers`' improvement requeue on `r`.
#[cfg(not(test))]
pub(crate) fn requeue(r: &EeUnitsPlayerRefs) {
    with_ref(r, |p| p.requeue());
}

/// The queue's own operations on unit type `a`: `what` 0 `EraseQueuedImprovements`, 1 `MoveQueuedImprovements(a, b)`,
/// 2 the portrait's improvement (the result: the first queued, 0x10 none).
pub fn ee_units_queued_op(q: &mut EeUnitsQueued, what: u32, a: u32, b: u32) -> u32 {
    match what {
        0 => {
            q.map.remove(&a);
        }
        1 => {
            if let Some(entry) = q.map.remove(&a) {
                q.map.insert(b, entry);
            }
        }
        _ => return q.map.get(&a).map_or(0x10, |e| e.1.first().copied().unwrap_or(0x10)),
    }
    0
}

/// The portrait's progress of unit type `a` (its timer; 0 without an entry).
pub fn ee_units_queued_timer(q: &EeUnitsQueued, a: u32) -> f32 {
    q.map.get(&a).map_or(0.0, |e| e.0)
}

/// TEST ONLY: the capture's digest of a queue (PLST): FNV-1a 64 of the count, then per entry its key, timer, count and
/// improvements as words.
pub fn ee_units_queued_digest(q: &EeUnitsQueued) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mut word = |w: u32| {
        for b in w.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x100000001b3);
        }
    };
    word(q.map.len() as u32);
    for (&key, (time, list)) in &q.map {
        word(key);
        word(time.to_bits());
        word(list.len() as u32);
        for &x in list {
            word(x);
        }
    }
    h
}

#[cfg(test)]
#[path = "player_tests.rs"]
mod tests;
