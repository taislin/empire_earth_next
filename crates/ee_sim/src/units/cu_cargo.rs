//! `EEComplexUnit`'s production queue and cargo bodies over its C++ members (the units' lane, round 6; were
//! EEComplexUnit.cpp): `UpdateJITManufacturing`, `CancelQueuedProduction`, `ToggleJITManufacturing`,
//! `RemoveResearch`, `ReplaceResearch`, `QueueResearchUncaptured`, `LoadCargo`, `GarrisonUnit`, `AddGarrison`,
//! `KillCargo`, `ReleaseCargo`, `ReplaceCargo`, `UnloadCargoAt`, `UnloadCargoAtTile`, `UnloadCargoNow`,
//! `OrderRepair`, `AddBuildTarget`, `AddContact`. The placement search uses [`CuCargoHost::find_placement`].

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cu_body::{CuHost, ProductionNotice};
use crate::units::cu_records::{Change, ClassField, DeathSwap, Field, FloatField, Link, Query};

/// `kTechNone`, `kAIKindHero`, the unit types, categories and actions the bodies test
const TECH_NONE: i64 = 100000;
const AI_KIND_HERO: i64 = 0x1b;
const UNIT_TYPE_FORTRESS: i64 = 0x2a0;
const UNIT_TYPE_AIRPORT: i64 = 0x42;
pub(super) const UNIT_TYPE_TELEPORTER: i64 = 0x313;
const UNIT_TYPE_PATH_POINT: i64 = 0xdf;
const UNIT_TYPE_SP15_SPACE_FIGHTER: i64 = 0x2f6;
const CATEGORY_LAND_CITIZEN: i64 = 6;
const CATEGORY_NAVAL_CITIZEN: i64 = 0x16;
const BUILDING_CATEGORIES: [i64; 5] = [2, 0x13, 0x19, 0x18, 0x1d];
const MOVEMENT_AIR: i64 = 1;
const ACTION_IDLE: i64 = 5000;

/// `ee_units_uu_find_placement`'s arguments (the point is the origin: the callers' `thePoint(0, 0, 0)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub unit: u64,
    pub x: u32,
    pub y: u32,
    pub size: i32,
    pub rings: i32,
    pub corners: bool,
    pub include_center: bool,
    pub face_point: bool,
    pub linked: bool,
}

/// The production and cargo bodies' host: the statements, and the placement search.
pub trait CuCargoHost: CuHost {
    /// `ee_units_uu_find_placement(&origin, p.unit, 0, p.x, p.y, p.size, p.rings, ..., m, 0)`
    fn find_placement(&mut self, p: &Placement, m: &mut [[f32; 4]; 4]) -> bool;
}

/// A `long` member's value as the C++ holds it.
fn long(value: i64) -> i32 {
    value as i32
}

/// A scenario ignores the hero limit. Read both rules from the same world
/// as the producing unit, before counting the player's other heroes.
#[derive(Clone, Copy)]
struct HeroLimit;

impl crate::units::cu_records::RecordQuery for HeroLimit {
    type Value = Option<i32>;

    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        if crate::world::WorldView::from_world(world).is_some_and(|v| v.game_options().get().mIsScenarioGame) {
            return None;
        }
        Some(
            crate::units::rec::unit_in(world, unit)
                .and_then(|u| world.player(u.rts.mPlayer?))
                .map_or(0, |p| p.fields.mHeroLimit),
        )
    }

    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> Self::Value {
        (read(crate::units::cu_records::Trace::ScenarioGame, 0, 0) == 0)
            .then(|| long(Query::HeroLimit.recorded(peer, read)))
    }
}

#[derive(Clone, Copy)]
struct HeroClass(i32);
impl crate::units::cu_records::RecordQuery for HeroClass {
    type Value = bool;
    fn resolve(self, world: &crate::World, _unit: u64) -> bool {
        u16::try_from(self.0)
            .ok()
            .and_then(|id| world.class(crate::ids::ClassId::new(id)))
            .is_some_and(|class| i64::from(class.fields.mAIKind) == AI_KIND_HERO)
    }
    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> bool {
        let class = Query::LookupClass(self.0).recorded(peer, &mut read) as u64;
        class != 0 && Query::SelectedClass(class, ClassField::AiKind).recorded(peer, read) == AI_KIND_HERO
    }
}

fn makes_hero<H: CuHost + ?Sized>(h: &mut H, unit: u64, node: u64) -> bool {
    let index = long(h.node_unit_class(unit, node));
    index > 0 && h.read_record(unit, HeroClass(index))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeroSlot {
    Reserve,
    Release,
}

impl HeroSlot {
    fn next(self, heroes: i32) -> Option<i32> {
        match self {
            Self::Reserve => Some(heroes.wrapping_add(1)),
            Self::Release => (heroes > 0).then_some(heroes.wrapping_sub(1)),
        }
    }
    fn apply(self, h: &mut (impl CuHost + ?Sized), unit: u64, node: u64) {
        let index = long(h.node_unit_class(unit, node));
        if index <= 0 {
            return;
        }
        #[cfg(not(test))]
        super::step::UnitStep::live(unit, |step| self.apply_in(step, HeroClass(index)));
        #[cfg(test)]
        {
            if !h.read_record(unit, HeroClass(index)) {
                return;
            }
            if self == Self::Release && long(h.read_record(unit, Query::HeroesInProduction)) <= 0 {
                return;
            }
            if let Some(next) = self.next(long(h.read_record(unit, Query::HeroesInProduction))) {
                h.write_record(unit, Change::HeroesInProduction(next));
            }
        }
    }
    fn apply_in(self, step: super::step::UnitStep<'_>, class: HeroClass) {
        use super::cu_records::RecordQuery;
        if !class.resolve(step.world, step.handle) {
            return;
        }
        let Some(player) = step.key.and_then(|id| step.world.units().get(id)?.rts.mPlayer) else {
            return;
        };
        let Some(owner) = step.world.player_mut(player) else {
            return;
        };
        if let Some(next) = self.next(owner.fields.mNumHeroesInProduction) {
            owner.fields.mNumHeroesInProduction = next;
        }
    }
}

/// A node's release: a technology made allowed again (`true`: the JIT list changed), or a hero's production slot
/// given back.
fn release_node<H: CuHost + ?Sized>(h: &mut H, unit: u64, node: u64) -> bool {
    if long(h.node_unit_class(unit, node)) <= 0 {
        h.set_node_allowed(unit, node, true);
        return true;
    }
    HeroSlot::Release.apply(h, unit, node);
    false
}

/// The last entry must be read again after each refund. When the queue
/// empties, retain its owner instead of acquiring it again to notify the UI.
#[derive(Clone, Copy)]
struct QueueTail {
    changed: bool,
}

enum Tail {
    Technology(i64),
    Empty(Option<ProductionNotice>),
}

impl crate::units::cu_records::RecordQuery for QueueTail {
    type Value = Tail;
    fn resolve(self, world: &crate::World, unit: u64) -> Tail {
        match crate::units::rec::unit_in(world, unit).and_then(|u| u.complex.mBuildQueue.last()) {
            Some(entry) => Tail::Technology(i64::from(entry.mTechnology)),
            None => {
                Tail::Empty((self.changed && !world.shared.shutting_down()).then(|| ProductionNotice::for_world(world)))
            }
        }
    }
    #[cfg(test)]
    fn recorded(
        self,
        peer: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> Tail {
        if Query::QueueSize.recorded(peer, &mut read) == 0 {
            Tail::Empty(
                (self.changed && read(crate::units::cu_records::Trace::ShuttingDown, 0, 0) == 0)
                    .then(ProductionNotice::recorded),
            )
        } else {
            Tail::Technology(Query::BackTech.recorded(peer, read))
        }
    }
}

/// `UpdateJITManufacturing()`: the current research and the whole build queue released and refunded (the queue
/// from the back).
pub fn update_jit<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let mut changed = false;
    let node = h.current_node(unit);
    if node != 0 && release_node(h, unit, node) {
        changed = true;
    }
    let notice = loop {
        let technology = match h.read_record(unit, QueueTail { changed }) {
            Tail::Technology(id) => id,
            Tail::Empty(notice) => break notice,
        };
        let node = h.research_node(unit, technology);
        if node != 0 && release_node(h, unit, node) {
            changed = true;
        }
        h.refund_technology(unit, node, 1.0);
        h.write_record(unit, Change::Field(Field::PopQueue));
    };
    if let Some(notice) = notice {
        h.post_jit(notice);
    }
}

/// `if (uc > 0 && hero && heroes > 0) heroes--` (the queue's cancel and removal)
pub(crate) fn release_queued_hero<H: CuHost + ?Sized>(h: &mut H, unit: u64, node: u64) {
    HeroSlot::Release.apply(h, unit, node);
}

impl super::step::UnitStep<'_> {
    fn production_orders(&mut self) -> Option<&mut Vec<crate::world::unit_fields::EeUnitsProductionEntry>> {
        Some(&mut self.world.units_mut().get_mut(self.key?)?.complex.mBuildQueue)
    }

    /// The refund can replace the queue. Remove just this entry before
    /// returning to the host and resolve the next one after the callback.
    fn take_order(mut self) -> Option<(i64, i64)> {
        let queue = self.production_orders()?;
        if queue.is_empty() {
            return None;
        }
        let order = queue.remove(0);
        Some((i64::from(order.mTechnology), i64::from(order.mFlag)))
    }

    /// Drain the unchanged prefix and its first match. The host must
    /// refund that one match before inspecting the remaining queue.
    fn remove_until(mut self, technology: i32, keep_next: bool, kept: &mut Vec<(i64, i64)>) -> Option<i64> {
        let queue = self.production_orders()?;
        let count = if keep_next {
            queue
                .iter()
                .position(|entry| super::uu_reads::is_same_research(entry.mTechnology, technology))
                .unwrap_or(queue.len())
        } else {
            queue.len()
        };
        kept.extend(queue.drain(..count).map(|entry| (i64::from(entry.mTechnology), i64::from(entry.mFlag))));
        if queue.is_empty() {
            return None;
        }
        Some(i64::from(queue.remove(0).mTechnology))
    }

    fn restore_orders(mut self, kept: Vec<(i64, i64)>) {
        let Some(queue) = self.production_orders() else { return };
        queue.clear();
        queue.extend(kept.into_iter().map(|(id, flag)| super::cu_records::production_entry(id, flag)));
    }

    fn replace_orders(mut self, technology: i32, new: i32) {
        let Some(queue) = self.production_orders() else { return };
        for i in (0..queue.len()).rev() {
            if queue[i].mTechnology == technology {
                if i64::from(new) == TECH_NONE {
                    queue.remove(i);
                } else {
                    queue[i].mTechnology = new;
                }
            }
        }
    }
}

fn cancel_front<H: CuHost + ?Sized>(_h: &mut H, unit: u64) -> Option<i64> {
    #[cfg(not(test))]
    {
        super::step::UnitStep::live(unit, |step| step.take_order().map(|entry| entry.0))
    }
    #[cfg(test)]
    {
        if _h.read_record(unit, Query::QueueSize) == 0 {
            return None;
        }
        let tech = _h.read_record(unit, Query::Technology(0));
        _h.write_record(unit, Change::Field(Field::RemoveProduction(0)));
        Some(tech)
    }
}

/// Find one entry to refund, leaving later entries in place for callbacks.
fn refund_match<H: CuHost + ?Sized>(
    _h: &mut H,
    unit: u64,
    technology: i32,
    keep_next: bool,
    kept: &mut Vec<(i64, i64)>,
) -> Option<i64> {
    #[cfg(not(test))]
    {
        super::step::UnitStep::live(unit, |step| step.remove_until(technology, keep_next, kept))
    }
    #[cfg(test)]
    {
        while _h.read_record(unit, Query::QueueSize) != 0 {
            let entry = (_h.read_record(unit, Query::Technology(0)), _h.read_record(unit, Query::FrontFlag));
            _h.write_record(unit, Change::Field(Field::RemoveProduction(0)));
            if keep_next && super::uu_reads::is_same_research(entry.0 as i32, technology) {
                return Some(entry.0);
            }
            kept.push(entry);
        }
        None
    }
}

/// `CancelQueuedProduction()`: the build queue emptied from the front, each entry allowed again and refunded.
pub fn cancel_queued_production<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    #[cfg(test)]
    if h.read_record(unit, Query::QueueSize) == 0 {
        return;
    }
    while let Some(technology) = cancel_front(h, unit) {
        let node = h.research_node(unit, technology);
        h.set_node_allowed(unit, node, true);
        release_queued_hero(h, unit, node);
        let node = h.research_node(unit, technology);
        h.refund_technology(unit, node, 1.0);
    }
}

/// `ToggleJITManufacturing()`: the current research cancelled and refunded.
pub fn toggle_jit<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    let current = h.read_record(unit, Query::Research);
    if current == TECH_NONE {
        return;
    }
    let node = h.current_node(unit);
    h.set_node_allowed(unit, node, true);
    release_queued_hero(h, unit, node);
    h.refund_technology(unit, node, 1.0);
    h.play_effect(unit, 100000);
    h.write_record(unit, Change::Field(Field::ProductionTime(0)));
}

/// `RemoveResearch(technology, remove_all)`: the matching queued entries (the first only unless `remove_all`, a
/// byte) allowed again and refunded, the rest kept in order; with none queued, the current research cancelled when
/// it matches (a land building's).
pub fn remove_research<H: CuHost + ?Sized>(h: &mut H, unit: u64, technology: i64, remove_all: i64) {
    let remove_all = remove_all as u8 != 0;
    let mut kept: Vec<(i64, i64)> = Vec::new();
    let mut retained = false;
    #[cfg(test)]
    let had_queue = h.read_record(unit, Query::QueueSize) != 0;
    #[cfg(not(test))]
    let had_queue = true;
    if had_queue {
        while let Some(order) = refund_match(h, unit, technology as i32, !retained || remove_all, &mut kept) {
            let node = h.research_node(unit, order);
            h.set_node_allowed(unit, node, true);
            retained = true;
            release_queued_hero(h, unit, node);
            let node = h.research_node(unit, order);
            h.refund_technology(unit, node, 1.0);
        }
    }
    if retained || !kept.is_empty() {
        #[cfg(not(test))]
        super::step::UnitStep::live(unit, |step| step.restore_orders(kept));
        #[cfg(test)]
        h.write_record(unit, Change::Field(Field::ClearQueue));
        #[cfg(test)]
        for (technology, flag) in kept {
            h.write_record(
                unit,
                Change::Field(Field::AppendProduction(crate::units::cu_records::production_entry(technology, flag))),
            );
        }
        if retained && !remove_all {
            return;
        }
    }
    if h.is_land_building(unit) {
        let current = h.read_record(unit, Query::Research);
        if crate::units::uu_reads::is_same_research(current as i32, technology as i32) {
            toggle_jit(h, unit);
        }
    }
}

/// `ReplaceResearch(technology, new)`: the current research's effect switched (a hero counted), the queued
/// entries of `technology` renamed (or, for no new technology, dropped), from the back.
pub fn replace_research<H: CuHost + ?Sized>(h: &mut H, unit: u64, technology: i64, new: i64) {
    let (technology, new) = (long(technology), long(new));
    if long(h.read_record(unit, Query::Research)) == technology {
        h.play_effect(unit, i64::from(new));
        if i64::from(new) == TECH_NONE {
            h.write_record(unit, Change::Field(Field::ProductionTime(0)));
        } else {
            let node = h.research_node(unit, i64::from(new));
            if node != 0 {
                HeroSlot::Reserve.apply(h, unit, node);
            }
        }
    }
    #[cfg(not(test))]
    super::step::UnitStep::live(unit, |step| step.replace_orders(technology, new));
    #[cfg(test)]
    {
        let size = h.read_record(unit, Query::QueueSize);
        if size as u64 == 0 {
            return;
        }
        let mut i = size - 1;
        while i >= 0 {
            if long(h.read_record(unit, Query::Technology(i as usize))) == technology {
                if i64::from(new) != TECH_NONE {
                    h.write_record(unit, Change::Field(Field::QueueTechnology(i as usize, new)));
                } else {
                    h.write_record(unit, Change::Field(Field::RemoveProduction(i as usize)));
                }
            }
            i -= 1;
        }
    }
}

/// `QueueResearchUncaptured(technology, front)`: an affordable, allowed entry (a hero within the limit) queued and
/// paid; a technology (no unit class, not kind 3) is no longer allowed.
pub fn queue_research<H: CuHost + ?Sized>(h: &mut H, unit: u64, technology: i64, front: bool) {
    let node = h.research_node(unit, technology);
    if !h.can_afford(unit, node) {
        return;
    }
    let mut allowed = h.node_allowed(unit, node);
    if allowed && makes_hero(h, unit, node) {
        allowed = h.read_record(unit, HeroLimit).is_none_or(|limit| h.hero_count(unit) < limit);
    }
    if !allowed {
        return;
    }
    let flag = h.read_record(unit, Query::JitManufacturing) != 0;
    let entry = crate::units::cu_records::production_entry(technology, i64::from(flag));
    let notice =
        h.production_edit(unit, if front { Field::PrependProduction(entry) } else { Field::AppendProduction(entry) });
    HeroSlot::Reserve.apply(h, unit, node);
    h.pay(unit, node);
    let index = long(h.node_unit_class(unit, node));
    let no_class = index < 0 || h.read_record(unit, Query::LookupClass(i64::from(index) as i32)) == 0;
    if no_class && h.node_kind(unit, node) != 3 {
        h.set_node_allowed(unit, node, false);
        h.post_jit(notice);
    }
}

/// `LoadCargo(cargo, ignore_room, arg3)`: 0 when the living cargo fits (or the room is ignored): its weight
/// taken, it is aboard (referenced, contained), off the map with its reason, the class told; else 7.
pub fn load_cargo<H: CuHost + ?Sized>(h: &mut H, unit: u64, cargo: u64, ignore_room: bool, arg3: bool) -> i64 {
    if !(Admission::Load { cargo, ignore_room }).apply(h, unit) {
        return 7;
    }
    h.reference_other(unit, cargo);
    if h.read_peer(unit, cargo, Query::Container) as u64 != unit {
        h.write_peer(unit, cargo, Change::Link(Link::Container, unit));
        h.reference_unit(unit);
    }
    h.take_off_map(unit, cargo);
    let info = h.off_map_info(unit, cargo);
    if info != 0 {
        if h.is_transport(unit) {
            let reason =
                if h.read_record(unit, Query::Class(ClassField::UnitType)) != UNIT_TYPE_FORTRESS { 1 } else { 6 };
            h.set_off_map_reason(info, reason);
        } else if h.read_record(unit, Query::Class(ClassField::UnitType)) == UNIT_TYPE_AIRPORT {
            h.set_off_map_reason(info, 5);
        }
    }
    h.cargo_added(unit, cargo, arg3);
    h.notice_if_selected(unit, cargo);
    0
}

/// `GarrisonUnit(cargo)`: when its weight fits the garrison, it joins (weight and population), leaves the map
/// (reason 7), dies and counts as a dead unit.
pub fn garrison_unit<H: CuHost + ?Sized>(h: &mut H, unit: u64, cargo: u64) -> bool {
    if !Admission::Garrison(cargo).apply(h, unit) {
        return false;
    }
    h.take_off_map(unit, cargo);
    let info = h.off_map_info(unit, cargo);
    if info != 0 {
        h.set_off_map_reason(info, 7);
    }
    h.kill_unit(cargo);
    let series = h.unit_dead_statistic(unit, cargo);
    if series != 0 {
        h.lower_statistics(unit, series);
    }
    true
}

/// `AddGarrison(amount, population)`: the weight added (never below 0) and the population set, if it fits.
pub fn add_garrison<H: CuHost + ?Sized>(h: &mut H, unit: u64, amount: i64, population: i64) -> bool {
    Admission::Adjust { amount: long(amount), population: long(population) }.apply(h, unit)
}

/// The capacity decision and its stores are atomic with respect to host
/// callbacks. Unit references, map removal and death handling follow it.
enum Admission {
    Load { cargo: u64, ignore_room: bool },
    Garrison(u64),
    Adjust { amount: i32, population: i32 },
}

impl Admission {
    fn apply(self, _h: &mut (impl CuHost + ?Sized), unit: u64) -> bool {
        #[cfg(not(test))]
        {
            super::step::UnitStep::live(unit, |mut step| self.update(&mut step))
        }
        #[cfg(test)]
        {
            self.update(&mut (_h, unit))
        }
    }
    fn update(self, r: &mut impl AdmissionRecords) -> bool {
        enum Population {
            Increase(i32),
            Set(i32),
        }
        let (amount, mode) = match self {
            Self::Load { cargo, ignore_room } => {
                let cost = r.cargo(cargo, Query::Class(ClassField::Weight));
                let room = r.read(Query::CargoRoom);
                if (room < cost && !ignore_room) || r.cargo(cargo, Query::HitPoints) <= 0 {
                    return false;
                }
                r.store(Change::Field(Field::CargoRoom(room.wrapping_sub(cost))));
                r.store(Change::Link(Link::AppendCargo, cargo));
                return true;
            }
            Self::Garrison(cargo) => {
                let (cost, value) = r.garrison_weight(cargo);
                (cost, Population::Increase(value))
            }
            Self::Adjust { amount, population } => (amount, Population::Set(population)),
        };
        let count = r.read(Query::GarrisonCount);
        let capacity = r.read(Query::Class(ClassField::GarrisonCapacity));
        if capacity.wrapping_sub(count) < amount {
            return false;
        }
        let count = count.wrapping_add(amount);
        r.store(Change::Field(Field::GarrisonCount(count)));
        let population = match mode {
            Population::Increase(weight) => r.read(Query::GarrisonPopulation).wrapping_add(weight),
            Population::Set(population) => {
                if count < 0 {
                    r.store(Change::Field(Field::GarrisonCount(0)));
                }
                population
            }
        };
        r.store(Change::Field(Field::GarrisonPopulation(population)));
        true
    }
}

trait AdmissionRecords {
    fn read(&mut self, query: Query) -> i32;
    fn cargo(&mut self, unit: u64, query: Query) -> i32;
    fn garrison_weight(&mut self, cargo: u64) -> (i32, i32);
    fn store(&mut self, change: Change);
}
impl AdmissionRecords for super::step::UnitStep<'_> {
    fn read(&mut self, query: Query) -> i32 {
        long(query.get(self.world, self.handle))
    }
    fn cargo(&mut self, unit: u64, query: Query) -> i32 {
        long(query.get(self.world, unit))
    }
    fn garrison_weight(&mut self, cargo: u64) -> (i32, i32) {
        let weight = self.cargo(cargo, Query::Class(ClassField::Weight));
        (weight, weight)
    }
    fn store(&mut self, change: Change) {
        self.change(change);
    }
}

#[cfg(test)]
impl<H: CuHost + ?Sized> AdmissionRecords for (&mut H, u64) {
    fn read(&mut self, query: Query) -> i32 {
        long(self.0.read_record(self.1, query))
    }
    fn cargo(&mut self, unit: u64, query: Query) -> i32 {
        long(self.0.read_peer(self.1, unit, query))
    }
    fn garrison_weight(&mut self, cargo: u64) -> (i32, i32) {
        let weight = Query::Class(ClassField::Weight);
        (self.cargo(cargo, weight), self.cargo(cargo, weight))
    }
    fn store(&mut self, change: Change) {
        self.0.write_record(self.1, change);
    }
}

/// The dead-unit statistics of a killed unit `dead` (KillCargo's; Kill's own are cu_body.rs's).
fn count_dead<H: CuHost + ?Sized>(h: &mut H, unit: u64, dead: u64, kind: i32) {
    if h.read_peer(unit, dead, Query::Class(ClassField::UnitType)) != UNIT_TYPE_PATH_POINT && !(5..=8).contains(&kind) {
        let category = h.read_peer(unit, dead, Query::Class(ClassField::Category));
        let series = if BUILDING_CATEGORIES.contains(&category) { 1 } else { 4 };
        h.unit_stats_reset(dead, series);
    }
    let series = h.unit_dead_statistic(unit, dead);
    if series != 0 {
        h.unit_stats_lower(dead, series);
    }
}

/// `KillCargo()`: every cargo unit killed (from the back) and counted in its player's statistics.
pub fn kill_cargo<H: CuHost + ?Sized>(h: &mut H, unit: u64) {
    while h.read_record(unit, Query::CargoCount) != 0 {
        let last = h.read_record(unit, Query::CargoCount) - 1;
        let cargo = h.read_record(unit, Query::Cargo(last as u32 as usize)) as u64;
        h.kill_unit(cargo);
        let Some(kind) = h.read_record(unit, DeathSwap(Some(cargo))) else { continue };
        if kind == 1 {
            continue;
        }
        count_dead(h, unit, cargo, kind);
    }
}

/// Replacement searches from the front. Release and immediate unloading
/// search from the back, even when several slots refer to the same passenger.
#[derive(Clone, Copy)]
enum CargoIndex {
    First(u64),
    Last(u64),
}

impl CargoIndex {
    fn find(self, count: usize, mut at: impl FnMut(usize) -> u64) -> Option<usize> {
        match self {
            Self::First(handle) => (0..count).find(|&i| at(i) == handle),
            Self::Last(handle) => (0..count).rev().find(|&i| at(i) == handle),
        }
    }
}

impl crate::units::cu_records::RecordQuery for CargoIndex {
    type Value = Option<usize>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let units = world.units();
        let slots = &units.get_by_handle(unit)?.complex.mCargo;
        self.find(slots.len(), |i| units.handle_of_opt(slots[i]))
    }
    #[cfg(test)]
    fn recorded(
        self,
        _: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> Self::Value {
        let count = Query::CargoCount.recorded(None, &mut read);
        self.find(count.try_into().ok()?, |i| Query::Cargo(i).recorded(None, &mut read) as u64)
    }
}

/// `ReleaseCargo(cargo)`: the cargo taken off the list (the class told, its weight given back), released.
pub fn release_cargo<H: CuHost + ?Sized>(h: &mut H, unit: u64, cargo: u64) {
    let Some(index) = h.read_record(unit, CargoIndex::Last(cargo)) else { return };
    h.cargo_removed(unit, cargo);
    h.write_record(unit, Change::UnloadCargo { cargo, index });
    h.notice_if_selected(unit, 0);
    h.dereference(unit, cargo);
    h.unit_container_dereference(cargo);
    h.write_peer(unit, cargo, Change::Link(Link::Container, 0));
}

/// `ReplaceCargo(old, new)`: `new` takes `old`'s place aboard (the room adjusted, never below 0).
pub fn replace_cargo<H: CuHost + ?Sized>(h: &mut H, unit: u64, old: u64, new: u64) {
    let index = h.read_record(unit, CargoIndex::First(old));
    let cost = long(h.read_peer(unit, new, Query::Class(ClassField::Weight)));
    let Some(index) = index else { return };
    let room = long(h.read_record(unit, Query::CargoRoom)).wrapping_add(long(h.read_peer(
        unit,
        old,
        Query::Class(ClassField::Weight),
    )));
    h.write_record(unit, Change::Field(Field::CargoRoom(room)));
    h.dereference(unit, old);
    h.unit_container_dereference(old);
    h.write_peer(unit, old, Change::Link(Link::Container, 0));
    h.write_record(unit, Change::Link(Link::CargoAt(index), new));
    let room = room.wrapping_sub(cost);
    h.write_record(unit, Change::Field(Field::CargoRoom(room)));
    h.write_record(unit, Change::Field(Field::CargoRoom(if room > 0 { room } else { 0 })));
    h.reference_other(unit, new);
    if h.read_peer(unit, new, Query::Container) as u64 != unit {
        h.write_peer(unit, new, Change::Link(Link::Container, unit));
        h.reference_unit(unit);
    }
}

fn citizen(category: i64) -> bool {
    category == CATEGORY_LAND_CITIZEN || category == CATEGORY_NAVAL_CITIZEN
}

/// `if (c->mContainer) c->mContainer->Dereference(); c->mContainer = NULL;`
fn drop_container<H: CuHost + ?Sized>(h: &mut H, unit: u64, cargo: u64) {
    if h.read_peer(unit, cargo, Query::Container) != 0 {
        h.unit_container_dereference(cargo);
    }
    h.write_peer(unit, cargo, Change::Link(Link::Container, 0));
}

/// `UnloadCargoAt(index, location)`: the living cargo placed (an aircraft at cruise altitude unless at an air base),
/// activated, idle; it leaves the list and its container; the answer is the cargo when something else still
/// references it, else 0.
pub fn unload_cargo_at<H: CuHost + ?Sized>(h: &mut H, unit: u64, index: i64, location: &[[f32; 4]; 4]) -> u64 {
    let cargo = h.read_record(unit, Query::Cargo(index as u32 as usize)) as u64;
    if long(h.read_peer(unit, cargo, Query::HitPoints)) > 0 {
        h.cargo_unloaded(unit, cargo);
        h.set_unit_transformation(unit, cargo, location);
        if h.read_peer(unit, cargo, Query::Class(ClassField::Domains)) & MOVEMENT_AIR != 0 {
            h.set_land_planet(cargo);
            if !h.is_air_base(unit) {
                // a copy of the location at cruise altitude (units round 14: was EECuSetTransformationAtZ)
                let mut t = *location;
                t[2][3] += h.read_peer(unit, cargo, FloatField::CruiseAltitude);
                h.set_unit_transformation(unit, cargo, &t);
            }
        }
        h.unloaded_activity(unit, cargo);
    }
    let category = h.read_peer(unit, cargo, Query::Class(ClassField::Category));
    if h.read_peer(unit, cargo, Query::IsHuman) == 0 && citizen(category) {
        drop_container(h, unit, cargo);
    }
    if long(h.read_peer(unit, cargo, Query::HitPoints)) > 0
        && (h.read_peer(unit, cargo, Query::IsHuman) != 0
            || (h.read_peer(unit, cargo, Query::Class(ClassField::Domains)) & MOVEMENT_AIR == 0
                && h.read_peer(unit, cargo, Query::Class(ClassField::UnitType)) != UNIT_TYPE_SP15_SPACE_FIGHTER))
    {
        h.unit_start_action(cargo, ACTION_IDLE);
        h.unit_action_changed(unit, cargo);
    }
    let category = h.read_peer(unit, cargo, Query::Class(ClassField::Category));
    if h.read_peer(unit, cargo, Query::IsHuman) != 0 || !citizen(category) {
        drop_container(h, unit, cargo);
    }
    let retained = h.write_record(unit, Change::UnloadCargo { cargo, index: index as usize });
    h.notice_if_selected(unit, 0);
    h.dereference(unit, cargo);
    if retained {
        cargo
    } else {
        0
    }
}

/// The identity (`GETransformation()`): the callers' placement before the search writes it.
fn identity() -> [[f32; 4]; 4] {
    let mut m = [[0.0; 4]; 4];
    for (i, row) in m.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    m
}

pub(super) fn transport_handle(cls: &crate::world::UnitClass) -> u64 {
    let category = cls.fields.mCategory;
    let kinds = if category < 256 { crate::units::kinds::EE_UNIT_CLASS_KINDS[category as usize] } else { 0 };
    if kinds & crate::units::kinds::EE_CLASS_KIND_TRANSPORT != 0 {
        cls.as_handle()
    } else {
        0
    }
}

/// Resolved from the same generation as the selected passenger. The recorded
/// room check runs after releasing the world, before testing hit points.
#[derive(Debug, PartialEq, Eq)]
pub struct RoomCheck {
    pub(super) class: u64,
    pub(super) complex: u64,
}

struct Passenger {
    index: i64,
    cargo: u64,
    check: Option<RoomCheck>,
}

impl Passenger {
    fn can_unload(self, h: &mut (impl CuHost + ?Sized), unit: u64, transport: bool) -> bool {
        self.check.is_none_or(|check| transport && h.transport_has_room(unit, check))
    }
}

#[derive(Clone, Copy)]
enum UnloadSlot {
    At(usize),
    LastMatch(u64),
}

impl crate::units::cu_records::RecordQuery for UnloadSlot {
    type Value = Option<Passenger>;

    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let units = world.units();
        let carrier = units.get_by_handle(unit)?;
        let slots = &carrier.complex.mCargo;
        let index = match self {
            Self::At(i) => i,
            Self::LastMatch(handle) => CargoIndex::Last(handle).find(slots.len(), |i| units.handle_of_opt(slots[i]))?,
        };
        let cargo = units.handle_of_opt(slots[index]);
        let check =
            carrier.unit.mUnitClass.and_then(|id| world.class(id)).filter(|class| class.fields.is_transport()).map(
                |class| RoomCheck {
                    class: transport_handle(class),
                    complex: units.handle_of_opt(units.get_by_handle(cargo).and_then(|u| u.unit.mComplexUnit)),
                },
            );
        Some(Passenger { index: index as i64, cargo, check })
    }
    #[cfg(test)]
    fn recorded(
        self,
        _: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> Self::Value {
        use crate::units::cu_records::Trace;
        let (index, cargo) = match self {
            Self::At(i) => (i as i64, Query::Cargo(i).recorded(None, &mut read) as u64),
            Self::LastMatch(handle) => {
                let index = CargoIndex::Last(handle).recorded(None, &mut read)? as i64;
                (index, handle)
            }
        };
        let check = (read(Trace::IsTransport, 0, 0) != 0).then_some(RoomCheck { class: 0, complex: cargo });
        Some(Passenger { index, cargo, check })
    }
}

/// `theTransportClass`: the transport kind of the class, for a transport (`IsTransport()` first)
fn transport_class<H: CuHost + ?Sized>(h: &mut H, unit: u64) -> bool {
    h.is_transport(unit) && h.transport_class(unit) != 0
}

/// The rings of an unload search: the transport class's unload range, else the stats' range (`UMFloatToLong`).
fn unload_rings<H: CuHost + ?Sized>(h: &mut H, unit: u64, transport: bool) -> i32 {
    let range = if transport { h.transport_unload_range(unit) } else { h.read_record(unit, FloatField::Range) };
    ee_base::math::um::lrintf(range)
}

/// `UnloadCargoAtTile(x, y, corners)`: every cargo unit that fits near the tile unloaded (from the back; a
/// teleporter's with the teleport effect), dead ones released; an unload-failed event when any stay aboard.
pub fn unload_cargo_at_tile<H: CuCargoHost + ?Sized>(h: &mut H, unit: u64, x: i64, y: i64, corners: bool) {
    let mut m = identity();
    let transport = transport_class(h, unit);
    let mut i = h.read_record(unit, Query::CargoCount) - 1;
    while i >= 0 {
        let Some(passenger) = h.read_record(unit, UnloadSlot::At(i as usize)) else { break };
        let cargo = passenger.cargo;
        if !passenger.can_unload(h, unit, transport) {
            i -= 1;
            continue;
        }
        if long(h.read_peer(unit, cargo, Query::HitPoints)) >= 1 {
            let rings = unload_rings(h, unit, transport);
            let p = Placement {
                unit: cargo,
                x: x as u32,
                y: y as u32,
                size: 1,
                rings,
                corners,
                include_center: true,
                face_point: false,
                linked: false,
            };
            if h.find_placement(&p, &mut m) {
                h.unload_cargo_at(unit, i, &m);
                h.show_teleport_arrival(unit, cargo);
            }
        } else {
            h.release_cargo(unit, cargo);
        }
        i -= 1;
    }
    if h.read_record(unit, Query::CargoCount) != 0 {
        let event = if transport { h.unload_failed_text(unit) } else { -1 };
        h.add_event(unit, event);
    }
}

/// `UnloadCargoNow(cargo)`: the cargo unloaded next to the transport (a dead one released): whether it was.
pub fn unload_cargo_now<H: CuCargoHost + ?Sized>(h: &mut H, unit: u64, cargo: u64) -> bool {
    let mut m = identity();
    let transport = transport_class(h, unit);
    let Some(passenger) = h.read_record(unit, UnloadSlot::LastMatch(cargo)) else { return false };
    let index = passenger.index;
    if !passenger.can_unload(h, unit, transport) {
        return false;
    }
    if long(h.read_peer(unit, cargo, Query::HitPoints)) <= 0 {
        h.release_cargo(unit, cargo);
        return true;
    }
    let rings = unload_rings(h, unit, transport);
    let linked = transport && (h.transport_domains(unit) >> 2) & 1 != 0;
    let p = Placement {
        unit: cargo,
        x: h.read_record(unit, Query::TileX) as u32,
        y: h.read_record(unit, Query::TileY) as u32,
        size: h.read_record(unit, Query::Class(ClassField::TileSize)) as i32,
        rings,
        corners: h.read_record(unit, Query::InUnitSet(99)) != 0,
        include_center: true,
        face_point: false,
        linked,
    };
    if h.find_placement(&p, &mut m) {
        h.unload_cargo_at(unit, index, &m);
        return true;
    }
    false
}

#[derive(Clone, Copy)]
struct BuildTarget;
impl crate::units::cu_records::RecordQuery for BuildTarget {
    type Value = Option<u64>;
    fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
        let id = crate::units::rec::unit_in(world, unit)?.complex.mGoalState?;
        let goal = world.goals().get(id)?;
        if goal.kind != crate::unit_ids::EEUnitGoalKind::kGoalBuildRepair as u8 {
            return None;
        }
        Some(match &goal.state {
            crate::world::GoalKind::Build(b) => b.target(),
            _ => 0,
        })
    }
    #[cfg(test)]
    fn recorded(
        self,
        _: Option<u64>,
        mut read: impl FnMut(crate::units::cu_records::Trace, u64, i64) -> i64,
    ) -> Self::Value {
        use crate::units::cu_records::Trace;
        (read(Trace::GoalIsBuild, 0, 0) != 0).then(|| read(Trace::BuildGoalTarget, 0, 0) as u64)
    }
}

/// `OrderRepair(target)`: the citizen's current build target kept first, its goals dropped, idle, `target` first in
/// its build queue (referenced once).
pub fn order_repair<H: CuHost + ?Sized>(h: &mut H, unit: u64, target: u64) {
    if let Some(current) = h.read_record(unit, BuildTarget) {
        h.reference_other(unit, current);
        h.write_record(unit, Change::Link(Link::PrependTarget, current));
    }
    h.drop_finished_goals(unit);
    h.clear_goals(unit);
    h.start_action(unit, ACTION_IDLE);
    h.action_changed(unit);
    let at = h.read_record(unit, Query::BuildQueueIndex(target));
    if at < 0 {
        h.reference_other(unit, target);
    } else {
        h.write_record(unit, Change::Field(Field::RemoveTarget(at as usize)));
    }
    h.write_record(unit, Change::Link(Link::PrependTarget, target));
    h.write_record(unit, Change::Field(Field::ClearShiftQueued));
}

/// `AddBuildTarget(target)`: `target` appended to the build queue unless queued.
pub fn add_build_target<H: CuHost + ?Sized>(h: &mut H, unit: u64, target: u64) {
    if h.read_record(unit, Query::BuildQueueIndex(target)) < 0 {
        h.reference_other(unit, target);
        h.write_record(unit, Change::Link(Link::AppendTarget, target));
    }
}

/// `AddContact(other)`: `other` added to the contacts unless there.
pub fn add_contact<H: CuHost + ?Sized>(h: &mut H, unit: u64, other: u64) {
    if h.read_record(unit, Query::ContactMissing(other)) != 0 {
        h.reference_other(unit, other);
        h.write_record(unit, Change::Field(Field::AddContact(other)));
    }
}

#[cfg(test)]
#[path = "cu_cargo_tests.rs"]
mod tests;
