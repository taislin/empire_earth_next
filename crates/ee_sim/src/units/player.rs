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

use crate::tech::nodes::BoundTree;
use std::ffi::c_void;

pub use crate::world::player_fields::{EeUnitsPlayerFields, EeUnitsQueued};

use crate::units::player_save::EeUnitsPlayerSaved;
#[cfg(test)]
use crate::units::player_stats::EeUnitsPlayerStats;
use crate::units::save_prim::SaveIo;

/// `kTributeFee`
pub const EE_UNITS_PLAYER_TRIBUTE_FEE: f32 = 0.4;
/// `kNoUnitClass`
pub const EE_UNITS_PLAYER_NO_UNIT_CLASS: u32 = 0xffff_ffff;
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

/// String table entries for rejected production and improvement requests.
#[repr(u16)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejection {
    MaximumBuilt = 23001,
    HeroLimit = 23000,
    Population = 10059,
    Construction = 10042,
    Research = 10061,
    Improvements = 10060,
}

/// Player decisions and effects. Tests can supply a focused model for each subsystem.
pub trait PlayerHost {
    #[cfg(test)]
    fn changes(&mut self) -> &mut dyn super::player_units::UnitChanges {
        panic!("unexpected player unit mutation")
    }
    #[cfg(not(test))]
    fn changes(&mut self) -> &mut dyn super::player_units::UnitChanges;

    fn node(&mut self, tech: i32) -> u64 {
        self.live().read(PlayerNode(tech)).map_or(0, crate::ids::TechNodeId::to_raw)
    }
    fn node_info(&mut self, node: u64) -> Node {
        crate::ids::TechNodeId::from_raw(node).and_then(|id| self.live().read(NodeInfo(id))).unwrap_or_default()
    }
    fn node_class(&mut self, node: u64, index: usize) -> i32 {
        self.live().read(NodeClass(crate::ids::TechNodeId::from_raw(node).expect("live node"), index))
    }
    fn available(&mut self, node: u64) -> bool {
        self.live().read(NodeAvailable(crate::ids::TechNodeId::from_raw(node).expect("live node")))
    }
    fn availability_flag(&mut self, node: u64) -> bool {
        self.live().read(NodeAvailabilityFlag(crate::ids::TechNodeId::from_raw(node).expect("a live tech node")))
    }
    fn set_available(&mut self, tech: i32, on: bool) {
        if let Some(tree) = self.live().read(PlayerTree) {
            tree.walk().set_node_available(tech, on);
        }
    }
    fn research(&mut self, tech: i32) {
        if let Some(tree) = self.live().read(PlayerTree) {
            tree.walk().research(tech, None);
        }
    }
    fn allow(&mut self, tech: i64, on: bool) {
        AllowTech { player: self.live().player as u64, tech: tech as i32, on }.apply();
    }
    fn obsolete(&mut self, tech: i64) -> bool {
        self.live().read(PlayerTechObsolete(tech as i32))
    }
    fn citizen_contains(&mut self, unit_type: u32) -> bool {
        self.live().read(CitizenContains(unit_type as i32))
    }
    fn cost(&mut self, node: u64, resource: i32, unit_class: i32) -> i32 {
        let cost =
            self.live().read(Price { node: crate::ids::TechNodeId::from_raw(node).expect("live node"), unit_class });
        cost.resource(resource, 1.0)
    }
    fn scale_cost(&mut self, cost: i32) -> i32 {
        with_player(self.live().player as u64, |pl| {
            pl.computer.as_deref().map_or(cost, |cp| cp.fields.scale_cost(cost))
        })
        .unwrap_or(cost)
    }
    fn civ_power(&mut self, power: i32) -> bool {
        super::player_civ::has_power(self.live().player as usize, power)
    }
    fn take(&mut self, resource: i32, amount: i32) {
        let p = self.live().player as u64;
        if with_player_mut(p, |pl| super::player_objects::take_resource(pl, i64::from(resource), amount)) == Some(true)
        {
            #[cfg(not(test))]
            crate::cp::player_game::ee_cp_pl_take_resource(p, resource, amount);
            #[cfg(test)]
            panic!("test requested the computer player's resource accounting");
        }
    }
    fn add(&mut self, resource: i32, amount: i32) {
        #[cfg(not(test))]
        super::player_kind::ee_units_player_add_resource(self.live().player, resource, amount);
        #[cfg(test)]
        panic!("unexpected resource credit {resource} {amount}");
    }
    fn lower_stat(&mut self, series: i32, value: i32) {
        #[cfg(not(test))]
        super::player_stats::series(self.live().player as u64, series).lower(value);
        #[cfg(test)]
        panic!("unexpected statistic debit {series} {value}");
    }

    /// Simulation-only test doubles can override the operations they exercise.
    #[cfg(test)]
    fn live(&self) -> &EeUnitsPlayerRefs {
        panic!("test requested a live player")
    }
    #[cfg(not(test))]
    fn live(&self) -> &EeUnitsPlayerRefs;
    #[cfg(test)]
    fn diplomacy(&mut self) -> &mut dyn super::player_diplomacy::Diplomacy {
        panic!("test host does not implement diplomacy")
    }
    #[cfg(not(test))]
    fn diplomacy(&mut self) -> &mut dyn super::player_diplomacy::Diplomacy;
    fn request_sharing(&mut self, other: u64, add: bool) {
        let h = self.live();
        if let Some(refs) = refs_of(h.resolve(other)) {
            with_ref(&refs, |p| p.sight_sharer(h.player as u64, add));
        }
    }
    fn complex_sight(&mut self, unit: u64, on: bool) {
        #[cfg(not(test))]
        {
            let complex = super::player_units::UnitQuery::Unit(unit)
                .read(|world, handle| {
                    let u = world.units().get_by_handle(handle)?;
                    world.units().get(u.unit.mComplexUnit?).map(|c| c.as_handle())
                })
                .flatten()
                .unwrap_or(0);
            super::player_diplomacy::set_sight(complex, on);
        }
        #[cfg(test)]
        panic!("unexpected complex sight {unit} {on}");
    }
    fn local(&self) -> bool {
        #[cfg(not(test))]
        {
            let player = self.live().player as u64;
            local_player(player) == Some(player)
        }
        #[cfg(test)]
        panic!("test did not provide a local player");
    }
    fn play_state(&mut self) -> PlayState {
        self.live().read(CurrentPlay)
    }
    fn refresh_group(&mut self) {
        if let Some(ui) = self.live().read(GroupRefresh) {
            ui.refresh_group();
        }
    }
    fn play_slavery_sound(&mut self) {
        let sounds = self.live().read(PlayerSounds);
        let sound = sounds.handle(crate::game_ids::EESoundID::kSoundSlavery as u32);
        sounds.play(sound, super::audio::Playback::Once([1., 0., 1.]));
    }
    fn foundation(&mut self, unit: u64) -> bool {
        super::player_units::UnitQuery::Unit(unit)
            .read(|world, handle| {
                let u = world.units().get_by_handle(handle)?;
                Some(world.units().get(u.unit.mComplexUnit?)?.complex.mIsFoundation)
            })
            .flatten()
            .unwrap_or(false)
    }
    fn change_level(&mut self, unit_type: i32, improvement: i32, delta: i32) {
        ChangeLevel { player: self.live().player as u64, unit_type, improvement, delta }.apply();
    }
    fn share_bonus(&mut self, remove: bool) {
        #[cfg(not(test))]
        super::player_units::share_bonus(remove);
        #[cfg(test)]
        panic!("unexpected share bonus {remove}");
    }
    fn wonder_factors(&mut self, unit_type: i64) -> (f32, f32) {
        let factor = self.live().read(WonderFactor(unit_type as u32));
        let row = ee_data::world_constants::EEWorldConstant::kWorldWonderHitPointBonus;
        (factor, ee_data::tables::ee_data_world_entry(row as u32).mFloatValue)
    }
    fn upgrade_hit_points(&mut self, index: usize, value: f32) {
        let (up, kind) = self.live().read(super::player_upgrades::UpgradeLink(index));
        #[cfg(not(test))]
        super::uu_body::upgrade_hit_points(
            &mut super::uu_body::game::Game::new(()),
            up,
            kind.map_or(0, |id| i64::from(id.raw())),
            value,
            self.live().player as u64,
        );
        #[cfg(test)]
        panic!("unexpected upgrade {up} {kind:?} {value}");
    }
    fn class(&mut self, t: i64) -> Option<Class> {
        self.live().read(super::player_upgrades::ClassAt(t as usize))
    }
    fn upgrade_values(&mut self, t: i32) -> Option<[i32; 4]> {
        self.live().read(super::player_upgrades::UpgradeStats(t as usize))
    }
    fn upgrade_type(&mut self, slot: usize) -> Option<Option<u32>> {
        self.live().read(super::player_upgrades::UpgradeAt(slot))
    }
    fn population_limit(&mut self) -> i32 {
        #[cfg(not(test))]
        return self.live().population_limit(0);
        #[cfg(test)]
        panic!("missing population limit")
    }
    fn extra_population(&mut self, _: i64) -> i32 {
        1
    }
    fn hero_count(&mut self, living: bool, requests: bool) -> i32 {
        #[cfg(not(test))]
        return self.live().hero_count(living, requests);
        #[cfg(test)]
        panic!("missing hero count {living} {requests}")
    }
    fn can_afford(&mut self, node: u64, unit_type: i32, count: i32) -> bool {
        #[cfg(not(test))]
        return self.live().can_afford(node, unit_type, count);
        #[cfg(test)]
        panic!("missing affordability {node} {unit_type} {count}")
    }
    fn level(&mut self, t: u32, index: i32) -> Option<i32> {
        self.live().read(super::player_upgrades::UpgradeLevel(t, index))
    }
    fn improvement(&mut self, t: u32, index: i32) -> Option<Improvement> {
        let (table, quote) = self.live().read(super::player_upgrades::Quote(t, index))?;
        let row = ee_data::tables::upgrade_by_addr(table);
        let limit = ee_data::world_constants::EEWorldConstant::kWorldUnitImprovementPointsMax;
        Some(quote.priced(
            index as usize,
            row.as_ref(),
            ee_data::tables::ee_data_world_entry(limit as u32).mLongValue as i32,
        ))
    }
    fn queued_cost(&mut self, _: u32, index: i32) -> i32 {
        super::improve::cost(index)
    }
    fn improvement_time(&mut self, index: u32, second: bool) -> i32 {
        let row = ee_data::world_constants::EEWorldConstant::kWorldImprovementTimeAreaEffect as u32;
        let entry = ee_data::tables::ee_data_world_entry(row.wrapping_add(index));
        if second {
            entry.mLongValue2 as i32
        } else {
            entry.mLongValue as i32
        }
    }
    fn pay_upgrade(&mut self, t: u32, index: i32) {
        let class = self.class(t.into()).map_or(0, |c| c.handle);
        #[cfg(not(test))]
        super::player_kind::pay_improvement(self.live().player as u64, class, index);
        #[cfg(test)]
        panic!("unexpected payment {class} {index}");
    }
    fn produce(&mut self, source: u64, made: usize) -> bool {
        let Some((class, complex, unit)) = self.live().read(super::player_upgrades::Production { source, made }) else {
            return false;
        };
        #[cfg(not(test))]
        return super::uc_produce::produce_unit(
            &mut super::uc_body::game::Game::default(),
            class,
            complex,
            unit,
            false,
        );
        #[cfg(test)]
        panic!("unexpected production {class} {complex} {unit}");
    }
    fn unit_node(&mut self, unit: u64) -> u64 {
        self.live().read(UnitNode(unit)).map_or(0, crate::ids::TechNodeId::to_raw)
    }

    /// Scenario games ignore the normal hero cap.
    fn is_scenario_game(&self) -> bool {
        scenario_for_player(self.live().player as u64)
    }

    #[cfg(test)]
    fn areas(&mut self) -> &mut dyn super::player_areas::Areas {
        panic!("unexpected area operation")
    }
    #[cfg(not(test))]
    fn areas(&mut self) -> &mut dyn super::player_areas::Areas;
    fn next_unit(&mut self, previous: u64) -> u64 {
        super::player_units::UnitQuery::Next { player: self.live().player as u64, previous }
            .read(|_, unit| unit)
            .unwrap_or(0)
    }
    #[cfg(test)]
    fn next_complex(&mut self, previous: u64) -> u64 {
        panic!("no complex iterator for {previous}");
    }
    fn player_count(&mut self) -> u32 {
        self.live().read(super::player_views::Players)
    }
    fn player_id(&mut self) -> u32 {
        with_player(self.live().player as u64, |pl| pl.raw_id()).unwrap_or(0)
    }
    fn player_at(&mut self, index: u32) -> u64 {
        self.live().read(super::player_views::PlayerAt(index))
    }
    fn counts_death(&mut self, unit: u64) -> bool {
        self.unit_info(unit).complex != 0
    }
    #[cfg(test)]
    fn queue_tech(&mut self, unit: u64, index: usize) -> i32 {
        panic!("no queue for {unit} at {index}");
    }
    #[cfg(test)]
    fn pending_population(&mut self) -> i32 {
        panic!("no pending queue")
    }
    fn set_contains(&mut self, set: i32, t: u32) -> bool {
        self.live().read(super::player_views::InSet(set, t))
    }
    #[cfg(test)]
    fn container_category(&mut self, unit: u64) -> i32 {
        panic!("no container category for {unit}");
    }
    /// Draw exactly once per matching producer. Release the world before
    /// advancing the stream, since its trace observer may reenter the game.
    fn producer_draw(&mut self, unit: u64, producer: u32) -> Option<f32> {
        super::player_units::UnitQuery::Unit(unit)
            .read(|world, handle| {
                let unit = crate::world::UnitView::from_world_handle(world, handle)?;
                let class = unit.class_in(world)?;
                (class.unit_type() as u32 == producer).then(|| world.shared.random.clone())
            })
            .flatten()
            .map(|random| random.generate())
    }
    /// Snapshot of unit `unit` for player bookkeeping.
    fn unit_info(&mut self, _unit: u64) -> crate::units::player_units::EeUnitsPlayerUnit {
        crate::units::player_units::EeUnitsPlayerUnit::default()
    }
    /// Resolve one link and its bookkeeping record. The next link must be read
    /// after any intervening callback that could change the owner's unit list.
    fn next_unit_info(&mut self, previous: u64) -> Option<(u64, crate::units::player_units::EeUnitsPlayerUnit)> {
        let unit = self.next_unit(previous);
        (unit != 0).then(|| (unit, self.unit_info(unit)))
    }
    fn improved_units(&mut self, unit_type: u32) -> Vec<(u64, super::player_units::EeUnitsPlayerUnit)> {
        let mut units = Vec::new();
        let mut previous = 0;
        while let Some((x, u)) = self.next_unit_info(previous) {
            previous = x;
            if u.unit_type == unit_type {
                units.push((x, u));
            }
        }
        units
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

/// Economic and production data copied under one tech store borrow.
#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    makes_unit: bool,
    pub(crate) unit_class: i64,
    cost_resource: i32,
    required_statistic: i32,
    required_value: i32,
    pub(crate) kind: i32,
    unit_classes: i64,
    researched: bool,
}
#[cfg(test)]
impl Node {
    pub(crate) fn for_test(kind: i32, unit_class: i64) -> Self {
        Self { kind, unit_class, ..Default::default() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Class {
    pub(crate) handle: u64,
    pub(crate) tech: i32,
    pub(crate) weight: i64,
    pub(crate) population: i32,
    pub(crate) teleporter: bool,
    pub(crate) hero: bool,
    pub(crate) improvements: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Improvement {
    pub(crate) can_upgrade: bool,
    pub(crate) cost: i32,
    pub(crate) total: i32,
    pub(crate) level: i32,
    pub(crate) max_level: i32,
    pub(crate) points_max: i32,
    pub(crate) step: f32,
    pub(crate) factor: f32,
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

/// Gold and iron share one balance check when metallurgy is active.
struct Metals {
    gold: i32,
    iron: i32,
}

impl Metals {
    fn read(saved: &EeUnitsPlayerSaved) -> Self {
        Self { gold: saved.mResourceCaps[GOLD as usize], iron: saved.mResourceCaps[IRON as usize] }
    }

    fn covers(&self, cost: i32) -> bool {
        self.gold.wrapping_add(self.iron) >= cost
    }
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

    fn tech_of(&mut self, unit_type: i64) -> (Option<Class>, i32) {
        let class = self.h.class(unit_type);
        let tech = class.map_or(crate::tech::tree::TECH_NONE, |c| c.tech);
        (class, tech)
    }

    /// `ScaleCost((long)(GetCost(r) * scale + 0.0001f)) * count`
    fn scaled_cost(&mut self, node: u64, resource: i32, unit_class: i32, scale: f32, count: i32) -> i32 {
        let cost = self.h.cost(node, resource, unit_class) as f32 * scale + 0.0001;
        self.h.scale_cost(trunc_long(cost)).wrapping_mul(count)
    }

    /// `CanAffordScaled`: every resource covers its scaled cost (with metallurgy iron and gold together).
    pub fn can_afford_scaled(&mut self, node: u64, unit_class: i32, scale: f32, count: i32) -> bool {
        if node == 0 {
            return false;
        }
        let mut result = true;
        let mut i: i32 = 2;
        while i < 7 && result {
            let amount = self.cap(i);
            result = amount >= self.scaled_cost(node, i, unit_class, scale, count);
            if !result
                && (i == 6 || i == 5)
                && self.h.civ_power(crate::tech_consts::EECivPowerID::kCivPowerMetallurgy as i32)
            {
                let cost = self
                    .scaled_cost(node, IRON, unit_class, scale, count)
                    .wrapping_add(self.scaled_cost(node, GOLD, unit_class, scale, count));
                if self.saved_ref(Metals::read).covers(cost) {
                    result = true;
                }
            }
            i += 1;
        }
        result
    }

    /// `CanAffordSingleResource`: the node's cost resource alone (or any one of the five, or iron and gold together
    /// with metallurgy) covers the cost, and the required statistic is reached.
    pub fn can_afford_single(&mut self, node: u64, unit_class: i32, count: i32) -> bool {
        if node == 0 {
            return false;
        }
        let n = self.h.node_info(node);
        let mut result = false;
        if n.cost_resource == 0 || n.required_value == 0 {
            return false;
        }
        if n.cost_resource != 1 && {
            let have = self.cap(n.cost_resource);
            let cost = self.h.cost(node, n.cost_resource, unit_class);
            have >= self.h.scale_cost(cost).wrapping_mul(count)
        } {
            result = true;
        } else {
            let mut i: i32 = 2;
            while i < 7 && !result {
                let amount = self.cap(i);
                let cost = self.h.cost(node, i, unit_class);
                result = amount >= self.h.scale_cost(cost).wrapping_mul(count);
                if !result
                    && (i == 6 || i == 5)
                    && self.h.civ_power(crate::tech_consts::EECivPowerID::kCivPowerMetallurgy as i32)
                {
                    let iron = self.h.cost(node, IRON, unit_class) as f32 + 0.0001;
                    let iron = self.h.scale_cost(trunc_long(iron)).wrapping_mul(count);
                    let gold = self.h.cost(node, GOLD, unit_class) as f32 + 0.0001;
                    let cost = iron.wrapping_add(self.h.scale_cost(trunc_long(gold)).wrapping_mul(count));
                    if self.saved_ref(Metals::read).covers(cost) {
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
    pub fn can_afford(&mut self, node: u64, unit_type: i32, count: i32) -> bool {
        self.can_afford_scaled(node, unit_type, 1.0, count) || self.can_afford_single(node, unit_type, count)
    }

    /// `CanAffordTechnology`
    pub fn can_afford_technology(&mut self, tech: i32, scale: f32, reason: &mut Option<Rejection>) -> bool {
        let node = self.h.node(tech);
        let result = self.can_afford_scaled(node, 0, scale, 1);
        if !result {
            *reason = Some(Rejection::Construction);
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
        reason: &mut Option<Rejection>,
    ) -> bool {
        let node = self.h.node(tech);
        if node == 0 || !self.h.available(node) {
            return false;
        }
        let n = self.h.node_info(node);
        let mut allowed = true;
        if n.makes_unit {
            if let Some(class) = self.h.class(n.unit_class) {
                let fits = class.weight == 0
                    || {
                        let need = class.population.wrapping_add(self.saved_ref(|s| s.mPopulationCount));
                        let extra = self.h.extra_population(n.unit_class);
                        need <= extra.wrapping_add(self.h.population_limit())
                    }
                    || (self.saved_ref(|s| s.mPopulationCount) == (self.h.population_limit()).wrapping_sub(1) && {
                        let need = class.population.wrapping_add(self.saved_ref(|s| s.mPopulationCount));
                        let extra = self.h.extra_population(n.unit_class);
                        need <= extra.wrapping_add(self.h.population_limit())
                    });
                if fits {
                    if class.teleporter {
                        allowed = self.fields_ref(|f| f.mNumTeleporters) < 1;
                        if !allowed {
                            *reason = Some(Rejection::MaximumBuilt);
                        }
                    }
                    if allowed && class.hero && !self.h.is_scenario_game() && wonder_mode != 0 {
                        let heroes = |me: &mut Self, a: bool, b: bool| me.h.hero_count(a, b);
                        match wonder_mode {
                            3 => allowed = heroes(self, true, true) < self.fields_ref(|f| f.mHeroLimit),
                            1 => allowed = heroes(self, false, true) < self.fields_ref(|f| f.mHeroLimit),
                            2 => allowed = heroes(self, true, false) < self.fields_ref(|f| f.mHeroLimit),
                            _ => {}
                        }
                        if !allowed {
                            *reason = Some(Rejection::HeroLimit);
                        }
                    }
                } else {
                    allowed = false;
                    *reason = Some(Rejection::Population);
                }
            }
        }
        if check_cost && allowed {
            allowed = self.h.can_afford(node, unit_class, count);
            if !allowed {
                *reason = Some(if n.makes_unit { Rejection::Construction } else { Rejection::Research });
            }
        }
        if allowed {
            allowed = n.unit_classes > 0;
            let mut i = n.unit_classes - 1;
            while i >= 0 && !allowed {
                let unit_type = self.h.node_class(node, i as usize);
                let (_, tech) = self.tech_of(i64::from(unit_type));
                let producer = self.h.node(tech);
                allowed = producer != 0 && self.h.node_info(producer).researched;
                i -= 1;
            }
        }
        allowed
    }

    /// `TakeResource` of iron and gold for `cost`, the larger of the two paying what the other cannot.
    fn take_gold_and_iron(&mut self, cost: i32, metals: Metals) {
        let (larger, smaller, balance) =
            if metals.gold >= metals.iron { (GOLD, IRON, metals.iron) } else { (IRON, GOLD, metals.gold) };
        self.h.take(larger, cost.wrapping_sub(balance));
        // The first debit may have changed the other balance.
        let remaining = self.cap(smaller);
        self.h.take(smaller, remaining);
    }

    /// `ScaleCost((long)(GetCost(r) * fraction))` (`Pay`'s: no `+ 0.0001f`)
    fn pay_cost(&mut self, node: u64, resource: i32, unit_type: i32, fraction: f32) -> i32 {
        let cost = self.h.cost(node, resource, unit_type) as f32 * fraction;
        self.h.scale_cost(trunc_long(cost))
    }

    /// `EEPlayer::Pay`: a single resource's cost when it can be paid so (and the required statistic lowered), else
    /// each resource's, iron and gold covering each other with metallurgy.
    pub fn pay(&mut self, node: u64, unit_type: i32, fraction: f32) {
        if node == 0 {
            return;
        }
        if self.can_afford_single(node, unit_type, 1) {
            let n = self.h.node_info(node);
            if n.cost_resource == 1 {
                for i in 2..7 {
                    let cost = self.pay_cost(node, i, unit_type, fraction);
                    if self.cap(i) >= cost {
                        self.h.take(i, cost);
                        break;
                    }
                }
            } else {
                let cost = self.pay_cost(node, n.cost_resource, unit_type, fraction);
                let resource = n.cost_resource;
                if cost > self.cap(resource) {
                    if (resource == 5 || resource == 6)
                        && self.saved_ref(Metals::read).covers(cost)
                        && self.h.civ_power(crate::tech_consts::EECivPowerID::kCivPowerMetallurgy as i32)
                    {
                        let metals = self.saved_ref(Metals::read);
                        self.take_gold_and_iron(cost, metals);
                    }
                } else {
                    self.h.take(resource, cost);
                }
            }
            self.h.lower_stat(n.required_statistic, n.required_value);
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
            if only_interchangeable && self.h.civ_power(crate::tech_consts::EECivPowerID::kCivPowerMetallurgy as i32) {
                let gold = self.pay_cost(node, GOLD, unit_type, fraction);
                let iron = self.pay_cost(node, IRON, unit_type, fraction);
                let cost = gold.wrapping_add(iron);
                let metals = self.saved_ref(Metals::read);
                if metals.covers(cost) {
                    self.take_gold_and_iron(cost, metals);
                    for i in 2..7 {
                        if i != 5 && i != 6 {
                            let other = self.pay_cost(node, i, unit_type, fraction);
                            self.h.take(i, other);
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
                self.h.take(i, cost);
            }
        }
    }

    /// `RefundTechnology`: each resource's cost times `fraction` added back.
    pub fn refund_technology(&mut self, node: u64, unit_type: i32, fraction: f32) {
        for i in 2..7 {
            let cost = self.h.cost(node, i, unit_type);
            let amount = trunc_long(self.h.scale_cost(cost) as f32 * fraction);
            self.h.add(i, amount);
        }
    }

    /// The node and the cost scale of unit type `unit_type`'s improvement at its queued level (`PayImprovement`'s
    /// and `RefundImprovement`'s start), or None.
    fn improvement_scale(&mut self, unit_type: u32, improvement: i32) -> Option<(u64, f32)> {
        let (class, tech) = self.tech_of(unit_type as i64);
        if class.is_none() || tech == crate::tech::tree::TECH_NONE {
            return None;
        }
        let node = self.h.node(tech);
        if node == 0 || !class.is_some_and(|c| c.improvements) {
            return None;
        }
        let factor = self.h.improvement(unit_type, improvement).map_or(0.0, |i| i.factor);
        Some((node, factor * self.level(unit_type, improvement) as f32))
    }

    /// `ScaleCost((long)(GetCost(r, 0) * scale + 0.0001f))`
    fn improvement_cost(&mut self, node: u64, resource: i32, scale: f32) -> i32 {
        let cost = self.h.cost(node, resource, 0) as f32 * scale + 0.0001;
        self.h.scale_cost(trunc_long(cost))
    }

    /// `EEPlayer::PayImprovement`: each resource's cost at the queued level; a short gold or iron paid by the other.
    pub fn pay_improvement(&mut self, unit_type: u32, improvement: i32) {
        let Some((node, scale)) = self.improvement_scale(unit_type, improvement) else { return };
        for i in 2..7 {
            let cost = self.improvement_cost(node, i, scale);
            let balance = self.cap(i);
            if balance.wrapping_sub(cost) < 0 {
                if i == IRON || i == GOLD {
                    let other = if i == IRON { GOLD } else { IRON };
                    self.h.take(other, cost.wrapping_sub(balance));
                    let remaining = self.cap(i);
                    self.h.take(i, remaining);
                }
            } else {
                self.h.take(i, cost);
            }
        }
    }

    /// `RefundImprovement`: each resource's cost at the queued level times `fraction` added back.
    pub fn refund_improvement(&mut self, unit_type: u32, improvement: i32, fraction: f32) {
        let Some((node, scale)) = self.improvement_scale(unit_type, improvement) else { return };
        for i in 2..7 {
            let cost = trunc_long(self.h.cost(node, i, 0) as f32 * scale + 0.0001);
            let amount = trunc_long(self.h.scale_cost(cost) as f32 * fraction);
            self.h.add(i, amount);
        }
    }

    // ---- the improvements
    /// `GetImprovementLevel`: the upgrade's level plus the queued ones (-1 without an upgrade).
    pub fn level(&mut self, unit_type: u32, improvement: i32) -> i32 {
        let Some(level) = self.h.level(unit_type, improvement) else { return -1 };
        let queued = self.queued_ref(|q| {
            q.map.get(&unit_type).map_or(0, |e| e.1.iter().filter(|&&x| x == improvement as u32).count())
        });
        level.wrapping_add(queued as i32)
    }

    /// `CountQueuedImprovements`: the queued ones past the first.
    pub fn count_queued(&mut self, unit_type: u32, improvement: i32) -> i32 {
        if self.h.level(unit_type, improvement).is_none() {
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
            points = points.wrapping_add(self.h.queued_cost(unit_type, x as i32));
        }
        points
    }

    /// `CanImprove`: allowed, upgradable, within the improvement points and the maximum level (the queue not counted).
    pub fn can_improve(&mut self, unit_type: u32, improvement: i32) -> bool {
        let (class, tech) = self.tech_of(unit_type as i64);
        if class.is_none() || tech == crate::tech::tree::TECH_NONE {
            return false;
        }
        let Some(i) = self.h.improvement(unit_type, improvement) else { return false };
        i.step > 0.0 && i.can_upgrade && i.cost.wrapping_add(i.total) <= i.points_max && i.level <= i.max_level
    }

    /// `CanBuy`: as `CanImprove` with the queue counted (unsigned), then the cost at the queued level affordable.
    pub fn can_buy(&mut self, unit_type: u32, improvement: i32, reason: &mut Option<Rejection>) -> bool {
        let (class, tech) = self.tech_of(unit_type as i64);
        if class.is_none() || tech == crate::tech::tree::TECH_NONE {
            return false;
        }
        let Some(i) = self.h.improvement(unit_type, improvement) else { return false };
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
        *reason = Some(Rejection::Improvements);
        false
    }

    /// `IsImprovementMaxed`: past the improvement points or the maximum level with the queue counted.
    pub fn is_improvement_maxed(&mut self, unit_type: u32, improvement: i32) -> bool {
        let (class, tech) = self.tech_of(unit_type as i64);
        if class.is_none() || tech == crate::tech::tree::TECH_NONE {
            return true;
        }
        let Some(i) = self.h.improvement(unit_type, improvement) else { return true };
        let points = self.points(unit_type, i.total);
        !(i.cost.wrapping_add(points) <= i.points_max && self.level(unit_type, improvement) <= i.max_level)
    }

    /// `QueueImprovement`: when it can be bought, paid (unless already) and queued at the back or the front.
    pub fn queue_improvement(&mut self, unit_type: u32, improvement: u32, front: bool, paid: bool) {
        if self.h.class(unit_type as i64).is_none() || !self.can_buy(unit_type, improvement as i32, &mut None) {
            return;
        }
        if !paid {
            self.h.pay_upgrade(unit_type, improvement as i32);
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
        let Some(improvement) = first.filter(|_| self.h.class(unit_type as i64).is_some()) else { return true };
        if !self.can_improve(unit_type, improvement as i32) {
            return false;
        }
        let time = if self.fields_ref(|f| f.mInstantBuild) {
            1.0
        } else {
            let second = self.h.level(unit_type, improvement as i32) != Some(1);
            self.h.improvement_time(improvement, second) as f32
        };
        self.queued_mut(|q| q.entry(unit_type).0 = time);
        if self.h.local() {
            self.h.refresh_group();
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
pub fn load_list(list: &mut Vec<u32>, file: &mut impl SaveIo) -> i32 {
    let mut size = 0;
    let mut result = file.read_ulong(&mut size);
    let mut element = 0;
    for _ in 0..size {
        result = file.read_ulong(&mut element);
        list.push(element);
    }
    result
}

/// `FSSaveVector<unsigned long>`: the size, then each element until a write fails.
pub fn save_list(list: &[u32], file: &mut impl SaveIo) -> i32 {
    let mut result = file.write_ulong(list.len() as u32);
    for &x in list {
        if result != 0 {
            break;
        }
        result = file.write_ulong(x);
    }
    result
}

// ---- the C ABI
/// Game-owned inputs for the player. Every method finishes before the
/// simulation borrows another player, unit or upgrade record.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlayState {
    pub loading: bool,
    pub game_screen: bool,
    pub clearing: bool,
    pub shutdown: bool,
    pub interface: bool,
}

struct CurrentPlay;
impl PlayerQuery for CurrentPlay {
    type Output = PlayState;
    fn read(self, world: &crate::World, _: u64) -> PlayState {
        let view = crate::world::WorldView::from_world(world);
        PlayState {
            loading: view.as_ref().is_some_and(|w| w.loading_saved_game()),
            game_screen: view.as_ref().is_some_and(|w| w.game_screen_active()),
            clearing: view.as_ref().is_some_and(|w| w.clearing()),
            shutdown: world.shared.shutting_down(),
            interface: world.shared.ui.current().is_some(),
        }
    }
}

/// Hold only the endpoint while posting, never a world borrow.
struct GroupRefresh;
impl PlayerQuery for GroupRefresh {
    type Output = Option<std::sync::Arc<crate::world::ui_posts::UiPosts>>;
    fn read(self, world: &crate::World, _: u64) -> Self::Output {
        world.shared.ui.current()
    }
}

struct PlayerSounds;
impl PlayerQuery for PlayerSounds {
    type Output = std::sync::Arc<super::audio::Sounds>;
    fn read(self, world: &crate::World, _: u64) -> Self::Output {
        world.shared.sounds.clone()
    }
}

struct WonderFactor(u32);
impl PlayerQuery for WonderFactor {
    type Output = f32;
    fn read(self, world: &crate::World, _: u64) -> f32 {
        super::player_civ::variant_factor(world, self.0)
    }
}

#[test]
fn player_presentations_follow_their_own_world() {
    use std::sync::Arc;
    let first = crate::World::new();
    let second = crate::World::new();
    let ui = Arc::new(crate::world::ui_posts::UiPosts::new(None));
    first.shared.ui.register(&ui);
    assert!(CurrentPlay.read(&first, 0).interface);
    assert!(!CurrentPlay.read(&second, 0).interface);
    assert!(Arc::ptr_eq(&GroupRefresh.read(&first, 0).unwrap(), &ui));
    assert!(GroupRefresh.read(&second, 0).is_none());
    first.shared.ui.unregister(&ui);
    assert!(GroupRefresh.read(&first, 0).is_none());
    assert!(Arc::ptr_eq(&PlayerSounds.read(&first, 0), &first.shared.sounds));
    assert!(!Arc::ptr_eq(&PlayerSounds.read(&first, 0), &second.shared.sounds));
}

/// A registered handle addresses the allocation, including an unplaced
/// player. A slot lookup requires an installed player. During
/// reload a registered player can still be waiting for its slot.
#[derive(Clone, Copy)]
pub enum PlayerLookup {
    Handle(u64),
    SlotOf(u64),
    Roster(super::player_units::Roster),
}

impl From<super::player_units::Roster> for PlayerLookup {
    fn from(roster: super::player_units::Roster) -> Self {
        Self::Roster(roster)
    }
}

impl From<u64> for PlayerLookup {
    fn from(handle: u64) -> Self {
        Self::Handle(handle)
    }
}

impl PlayerLookup {
    fn missing(self) -> bool {
        matches!(self, Self::Handle(0) | Self::SlotOf(0))
    }

    fn get(self, world: &crate::World) -> Option<&crate::world::Player> {
        match self {
            Self::Handle(h) => world.player_by_handle(h),
            Self::Roster(source) => world.player_by_handle(source.resolve(world)),
            Self::SlotOf(h) => world.player(world.player_id_of_addr(h as usize)?),
        }
    }

    fn get_mut(self, world: &mut crate::World) -> Option<&mut crate::world::Player> {
        match self {
            Self::Handle(h) => world.player_by_handle_mut(h),
            Self::Roster(source) => world.player_by_handle_mut(source.resolve(world)),
            Self::SlotOf(h) => world.player_mut(world.player_id_of_addr(h as usize)?),
        }
    }
}

/// Project a live player from `world`.
pub fn with_player_in<R>(
    world: &crate::World,
    player: impl Into<PlayerLookup>,
    f: impl FnOnce(&crate::world::Player) -> R,
) -> Option<R> {
    let key = player.into();
    if key.missing() {
        return None;
    }
    key.get(world).map(f)
}

/// Project a live player without holding the arena over callbacks.
#[track_caller]
pub fn with_player<R>(player: impl Into<PlayerLookup>, f: impl FnOnce(&crate::world::Player) -> R) -> Option<R> {
    let key = player.into();
    if key.missing() {
        return None;
    }
    crate::world::game_hooks::with_world(|world| key.get(world).map(f))
}

/// Update a live player in `world` through the same allocation or slot selection as `with_player_in`.
pub fn with_player_mut_in<R>(
    world: &mut crate::World,
    player: impl Into<PlayerLookup>,
    f: impl FnOnce(&mut crate::world::Player) -> R,
) -> Option<R> {
    let key = player.into();
    if key.missing() {
        return None;
    }
    key.get_mut(world).map(f)
}

/// Update a live player through the same allocation or slot selection as `with_player`.
#[track_caller]
pub fn with_player_mut<R>(
    player: impl Into<PlayerLookup>,
    f: impl FnOnce(&mut crate::world::Player) -> R,
) -> Option<R> {
    let key = player.into();
    if key.missing() {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|world| key.get_mut(world).map(f))
}

/// Optional simulation callers have no player before a slot is assigned.
/// The handle also covers staged players during loading.
pub fn refs_of(player: u64) -> Option<EeUnitsPlayerRefs> {
    (player != 0).then_some(EeUnitsPlayerRefs { player: player as *mut c_void })
}

/// UI callers can retain an empty slot and use the query's usual fallback.
pub fn ee_units_player_refs(player: *const c_void) -> EeUnitsPlayerRefs {
    EeUnitsPlayerRefs { player: player.cast_mut() }
}

/// Player identity only. Each operation resolves its own live records.
#[derive(Clone, Copy)]
pub struct EeUnitsPlayerRefs {
    pub player: *mut c_void,
}

/// Read the current published slot from the participant's session. The
/// published player can differ from the installed owner while loading.
#[cfg(not(test))]
pub(super) fn local_player(participant: u64) -> Option<u64> {
    with_player(participant, |owner| {
        crate::world::view::WorldPublication::for_player(Some(crate::world::PlayerView::from_player(owner)))
            .read()
            .view()?
            .current_player()
            .map(|p| p.handle())
    })
    .flatten()
}

pub(super) fn scenario_for_player(player: u64) -> bool {
    with_player(player, |owner| {
        crate::world::view::WorldPublication::for_player(Some(crate::world::PlayerView::from_player(owner)))
            .read()
            .view()
            .is_some_and(|world| world.game_options().get().mIsScenarioGame)
    })
    .unwrap_or(false)
}

/// A query copies its result from a borrowed simulation world. A result
/// cannot borrow the world across subsequent operations or callbacks.
pub(crate) trait PlayerQuery: Sized {
    type Output;
    fn read(self, w: &crate::World, player: u64) -> Self::Output;
    #[allow(dead_code)]
    fn query_in(self, w: &crate::World, player: impl Into<super::player_units::Roster>) -> Self::Output {
        let source = player.into();
        self.read(w, source.resolve(w))
    }
    fn query(self, player: impl Into<super::player_units::Roster>) -> Self::Output {
        let source = player.into();
        crate::world::game_hooks::with_world(|w| self.read(w, source.resolve(w)))
    }
}

/// Resolve the published player, including a staged player during load,
/// together with the class and its corresponding upgrade.
pub fn current_upgrade_name(key: super::rec::ClassRef) -> Option<Vec<u8>> {
    struct Name(super::rec::ClassRef);
    impl PlayerQuery for Name {
        type Output = Option<Vec<u8>>;
        fn read(self, world: &crate::World, handle: u64) -> Self::Output {
            let player = world.player_by_handle(handle)?;
            let class = self.0.resolve(world)?;
            let upgrade = *player.objects.upgrades.get(class.fields.mUnitType as usize)?;
            Some(world.upgrade(upgrade)?.name().bytes_vec())
        }
    }
    Name(key).query(super::player_units::Roster::Current)
}

/// Like PlayerQuery, an edit returns owned data. This lets the next phase
/// invoke the game or resume a roster walk without retaining a world guard.
pub(crate) trait PlayerMutation: Sized {
    type Output;
    fn apply_in(self, world: &mut crate::World) -> Self::Output;
    fn apply(self) -> Self::Output {
        crate::world::game_hooks::with_world_mut(|world| self.apply_in(world))
    }
}

struct ChangeLevel {
    player: u64,
    unit_type: i32,
    improvement: i32,
    delta: i32,
}

impl PlayerMutation for ChangeLevel {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        let Ok(index) = usize::try_from(self.unit_type) else { return };
        let Some(&handle) = world.player_by_handle(self.player).and_then(|p| p.objects.upgrades.get(index)) else {
            return;
        };
        let Some((upgrade, classes)) = world.upgrade_and_class_table_mut(handle) else { return };
        let (base, projectile) = upgrade.linked_classes(classes);
        super::improvement::change_level_with_classes(upgrade, base, projectile, self.improvement, self.delta);
    }
}

struct PlayerTree;
impl PlayerQuery for PlayerTree {
    type Output = Option<BoundTree>;
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        BoundTree::resolve(w, w.player_by_handle(p)?.objects.mTechnologies?)
    }
}

struct PlayerNode(i32);
impl PlayerQuery for PlayerNode {
    type Output = Option<crate::ids::TechNodeId>;
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        w.tech().tree_get(w.player_by_handle(p)?.objects.mTechnologies?, self.0)
    }
}

struct UnitNode(u64);
impl PlayerQuery for UnitNode {
    type Output = Option<crate::ids::TechNodeId>;
    fn read(self, w: &crate::World, p: u64) -> Self::Output {
        let (tree, technology) = super::player_upgrades::UnitTechnology(self.0).read(w, p)?;
        w.tech().tree_get(tree?, technology)
    }
}

struct NodeInfo(crate::ids::TechNodeId);
impl PlayerQuery for NodeInfo {
    type Output = Option<Node>;
    fn read(self, w: &crate::World, _: u64) -> Self::Output {
        let store = w.tech();
        let data = store.node_data(self.0)?;
        let d = &data.fields;
        Some(Node {
            makes_unit: d.mMakesUnit,
            unit_class: d.mUnitClass as i64,
            cost_resource: d.mCostResource as i32,
            required_statistic: d.mRequiredStatistic as i32,
            required_value: d.mRequiredStatisticValue as i32,
            kind: d.mKind as i32,
            unit_classes: data.unit_classes().len() as i64,
            researched: store.fields(self.0).mIsResearched,
        })
    }
}

struct NodeClass(crate::ids::TechNodeId, usize);
impl PlayerQuery for NodeClass {
    type Output = i32;
    fn read(self, w: &crate::World, _: u64) -> i32 {
        w.tech().node_data(self.0).map_or(0, |d| d.unit_class(self.1))
    }
}

struct NodeAvailable(crate::ids::TechNodeId);
impl PlayerQuery for NodeAvailable {
    type Output = bool;
    fn read(self, w: &crate::World, _: u64) -> bool {
        w.tech().is_available(self.0)
    }
}

struct NodeAvailabilityFlag(crate::ids::TechNodeId);
impl PlayerQuery for NodeAvailabilityFlag {
    type Output = bool;
    fn read(self, w: &crate::World, _: u64) -> bool {
        w.tech().fields(self.0).mIsAvailable
    }
}

struct PlayerTechObsolete(i32);
impl PlayerQuery for PlayerTechObsolete {
    type Output = bool;
    fn read(self, w: &crate::World, p: u64) -> bool {
        PlayerNode(self.0).read(w, p).is_some_and(|n| w.tech().is_obsolete(n))
    }
}

struct CitizenContains(i32);
impl PlayerQuery for CitizenContains {
    type Output = bool;
    fn read(self, w: &crate::World, p: u64) -> bool {
        let node =
            PlayerNode(crate::tech_tree_ids::EETechTreeTechID::kTechCitizen as i32).read(w, p).expect("the citizen");
        w.tech().node_data(node).expect("the citizen's data").contains_class(self.0)
    }
}

struct AllowTech {
    player: u64,
    tech: i32,
    on: bool,
}
impl PlayerMutation for AllowTech {
    type Output = ();
    fn apply_in(self, world: &mut crate::World) {
        let Some(tree) = world.player_by_handle(self.player).and_then(|p| p.objects.mTechnologies) else { return };
        if let Some(node) = world.tech().tree_get(tree, self.tech) {
            world.tech_mut().fields_mut(node).mIsAllowed = self.on;
        }
    }
}
struct Price {
    node: crate::ids::TechNodeId,
    unit_class: i32,
}
impl PlayerQuery for Price {
    type Output = crate::tech::pricing::PreparedCost;
    fn read(self, w: &crate::World, _: u64) -> Self::Output {
        Self::Output::in_world(w, self.node, self.unit_class)
    }
}

impl EeUnitsPlayerRefs {
    pub(crate) fn resolve(&self, other: u64) -> u64 {
        if other == 0 {
            self.player as u64
        } else {
            other
        }
    }
    pub(crate) fn read<Q: PlayerQuery>(&self, q: Q) -> Q::Output {
        q.query(self.player as u64)
    }
}

impl PlayerHost for EeUnitsPlayerRefs {
    #[cfg(not(test))]
    fn changes(&mut self) -> &mut dyn super::player_units::UnitChanges {
        self
    }

    #[cfg(not(test))]
    fn diplomacy(&mut self) -> &mut dyn super::player_diplomacy::Diplomacy {
        self
    }
    fn live(&self) -> &EeUnitsPlayerRefs {
        self
    }

    fn counts_death(&mut self, unit: u64) -> bool {
        super::player_units::UnitQuery::Unit(unit).read(super::player_units::counts_death).unwrap_or(false)
    }

    fn unit_info(&mut self, unit: u64) -> crate::units::player_units::EeUnitsPlayerUnit {
        crate::units::player_units::UnitQuery::Unit(unit).bookkeeping().map(|(_, info)| info).unwrap_or_default()
    }

    fn next_unit_info(&mut self, previous: u64) -> Option<(u64, crate::units::player_units::EeUnitsPlayerUnit)> {
        crate::units::player_units::UnitQuery::Next { player: self.player as u64, previous }.bookkeeping()
    }
    fn improved_units(&mut self, unit_type: u32) -> Vec<(u64, super::player_units::EeUnitsPlayerUnit)> {
        self.read(super::player_units::ImprovedUnits(unit_type))
    }

    #[cfg(not(test))]
    fn areas(&mut self) -> &mut dyn super::player_areas::Areas {
        self
    }
}

/// Run a synchronous operation with the player's typed bookkeeping and
/// registered services. No world borrow spans the operation or its callbacks.
pub fn with_ref<R>(r: &EeUnitsPlayerRefs, body: impl FnOnce(&mut Player<EeUnitsPlayerRefs>) -> R) -> R {
    let mut h = *r;
    body(&mut Player { h: &mut h, backing: PlayerBacking::World(r.player as usize as u64) })
}

/// `RepairPointers`' improvement requeue on `r`.
#[cfg(not(test))]
pub(crate) fn requeue(r: &EeUnitsPlayerRefs) {
    with_ref(r, |p| p.requeue());
}

impl EeUnitsQueued {
    pub fn erase(&mut self, unit_type: u32) {
        self.map.remove(&unit_type);
    }

    pub fn move_improvements(&mut self, from: u32, to: u32) {
        if let Some(entry) = self.map.remove(&from) {
            self.map.insert(to, entry);
        }
    }

    /// The portrait uses 0x10 when no improvement is queued.
    pub fn first_improvement(&self, unit_type: u32) -> u32 {
        self.map.get(&unit_type).and_then(|entry| entry.1.first()).copied().unwrap_or(0x10)
    }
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
