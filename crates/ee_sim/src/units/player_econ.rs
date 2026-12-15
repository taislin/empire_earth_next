//! The player's economy and improvement decisions as `EEPlayer`'s members call them, each with its TEST ONLY PLEC
//! record (the world lane, round 2: were EEPlayer.cpp's members over `EEPlayerEconScope`): the outermost decision on
//! the thread that runs the players' ticks (the PLST capture's) records its kind, the
//! player's id, its arguments, its result, its reason text's length (-1 without one), then the player's resources
//! and population after it. A decision another one calls (`CanAffordScaled` inside `CanAffordRepair`) is not
//! recorded. The decisions are player.rs's and player_units.rs's.

#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use std::collections::HashSet;
use std::thread::{self, ThreadId};

use crate::units::player::{Player, PlayerHost, Rejection};

use ee_base::ustring::EeUWideStringObj;

/// Stable PLEC trace identifiers. They never select the operation to run.
#[derive(Clone, Copy)]
enum Trace {
    Produce = 1,
    Afford = 2,
    Pay = 6,
    PayImprovement = 7,
    Refund = 8,
    Buy = 10,
    Improve = 11,
    Maxed = 12,
    Level = 13,
    CountQueued = 14,
    Advance = 15,
    Queue = 16,
    Remove = 17,
    Repair = 18,
    Population = 19,
    Heroes = 21,
    Apply = 22,
}

/// Scope shared by all player hosts writing one recording. A virtual call can
/// re-enter through a new host, including before the first tick is captured.
#[derive(Default)]
pub(crate) struct EconCapture {
    tick_thread: Option<ThreadId>,
    active: HashSet<ThreadId>,
}

impl EconCapture {
    pub(crate) fn note_tick(&mut self) {
        self.tick_thread = Some(thread::current().id());
    }

    fn on_tick_thread(&self) -> bool {
        self.tick_thread == Some(thread::current().id())
    }

    fn enter(&mut self) -> bool {
        self.active.insert(thread::current().id())
    }

    fn leave(&mut self) {
        self.active.remove(&thread::current().id());
    }
}

pub trait EconHost {
    /// Claim the outer scope for this thread. Only its owner must leave.
    fn enter_decision(&mut self) -> bool;
    fn leave_decision(&mut self);
    /// Whether the recording is active and this thread owns its player ticks.
    fn capturing(&mut self) -> bool;
    fn commit(&mut self, record: &[i32]);
    /// the node's id (-1: none or no data)
    fn node_id(&mut self, node: u64) -> i32;
    /// a unit class's `mUnitType`
    fn class_type(&mut self, class: u64) -> u32;
    /// a unit's `mStats->mMaxHitPoints`, `mUnitClass->GetTechnology()`, `mUnitClass->GetUnitType()`
    fn unit_max_hit_points(&mut self, unit: u64) -> u32;
    fn unit_technology(&mut self, unit: u64) -> i32;
    fn unit_type(&mut self, unit: u64) -> u32;
    /// a `UWideString`'s `GetLength()`
    fn reason_text(&mut self, text: &mut EeUWideStringObj, reason: Option<Rejection>) -> i32;
    /// the player's id, resources 2..6 and population
    fn player_record(&mut self) -> (i32, [i32; 5], i32);
}

/// Each decision borrows the same player and capture owner. Only the outermost
/// call on the tick thread appends to the trace.
pub struct Economy<'a, 'p, H: PlayerHost + ?Sized, E: EconHost + ?Sized> {
    p: &'a mut Player<'p, H>,
    e: &'a mut E,
}
impl<H: PlayerHost + ?Sized, E: EconHost + ?Sized> Economy<'_, '_, H, E> {
    pub fn can_produce(
        self,
        (tech, class, count): (i32, i32, i32),
        check: bool,
        wonder: i32,
        text: Option<&mut EeUWideStringObj>,
    ) -> bool {
        let s = Decision::new(self.e);
        let mut why = None;
        let ok = self.p.can_produce(tech, class, count, check, wonder, &mut why);
        s.explain(Trace::Produce, &[tech, class, count, check as i32, wonder, text.is_some() as i32], ok, text, why)
    }
    pub fn can_afford(self, node: u64, order: (i32, i32)) -> bool {
        let s = Decision::new(self.e);
        let id = s.host.node_id(node);
        let (ty, count) = order;
        let ok = self.p.can_afford(node, ty, count);
        s.finish(Trace::Afford, &[id, ty, count], ok)
    }
    pub fn pay(self, node: u64, ty: i32, fraction: f32) {
        let s = Decision::new(self.e);
        self.p.pay(node, ty, fraction);
        let id = s.host.node_id(node);
        s.finish(Trace::Pay, &[id, ty, fraction.to_bits() as i32], 0);
    }
    pub fn pay_improvement(self, class: u64, index: i32) {
        let s = Decision::new(self.e);
        let ty = if class != 0 {
            let ty = s.host.class_type(class);
            self.p.pay_improvement(ty, index);
            ty as i32
        } else {
            -1
        };
        s.finish(Trace::PayImprovement, &[ty, index], 0);
    }
    pub fn refund(self, node: u64, ty: i32, fraction: f32) {
        let s = Decision::new(self.e);
        self.p.refund_technology(node, ty, fraction);
        let id = s.host.node_id(node);
        s.finish(Trace::Refund, &[id, ty, fraction.to_bits() as i32], 0);
    }
    pub fn can_buy(self, ty: u32, index: i32, text: Option<&mut EeUWideStringObj>) -> bool {
        let s = Decision::new(self.e);
        let mut why = None;
        let ok = self.p.can_buy(ty, index, &mut why);
        s.explain(Trace::Buy, &[ty as i32, index, text.is_some() as i32], ok, text, why)
    }
    pub fn can_improve(self, ty: u32, index: i32, text: Option<&mut EeUWideStringObj>) -> bool {
        let s = Decision::new(self.e);
        let ok = self.p.can_improve(ty, index);
        s.explain(Trace::Improve, &[ty as i32, index, text.is_some() as i32], ok, text, None)
    }
    pub fn maxed(self, ty: u32, index: i32) -> bool {
        let s = Decision::new(self.e);
        s.finish(Trace::Maxed, &[ty as i32, index], self.p.is_improvement_maxed(ty, index))
    }
    pub fn level(self, ty: u32, index: i32) -> i32 {
        let s = Decision::new(self.e);
        s.finish(Trace::Level, &[ty as i32, index], self.p.level(ty, index))
    }
    pub fn queued(self, ty: u32, index: i32) -> i32 {
        let s = Decision::new(self.e);
        s.finish(Trace::CountQueued, &[ty as i32, index], self.p.count_queued(ty, index))
    }
    pub fn advance(self, ty: u32) -> bool {
        let s = Decision::new(self.e);
        s.finish(Trace::Advance, &[ty as i32], self.p.advance(ty))
    }
    pub fn queue(self, ty: u32, index: u32, front: bool, paid: bool) {
        let s = Decision::new(self.e);
        self.p.queue_improvement(ty, index, front, paid);
        s.finish(Trace::Queue, &[ty as i32, index as i32, front as i32, paid as i32], 0);
    }
    pub fn remove_queued(self, ty: u32, index: i32, not_running: bool) {
        let s = Decision::new(self.e);
        self.p.remove_queued(ty, index, not_running);
        s.finish(Trace::Remove, &[ty as i32, index, not_running as i32], 0);
    }
    pub fn can_repair(self, (unit, other): (u64, u64), amount: u32) -> bool {
        let s = Decision::new(self.e);
        let maximum = s.host.unit_max_hit_points(unit);
        let tech = s.host.unit_technology(unit);
        let node = self.p.h.node(tech);
        let other_type = s.host.unit_type(other) as i32;
        let scale = amount as f32 / maximum as f32;
        let ok = self.p.can_afford_scaled(node, other_type, scale, 1);
        let ty = s.host.unit_type(unit) as i32;
        s.finish(Trace::Repair, &[ty, other_type, amount as i32], ok)
    }
    pub fn total_population(self, pending: bool, garrisoned: bool) -> i32 {
        let s = Decision::new(self.e);
        s.finish(Trace::Population, &[pending as i32, garrisoned as i32], self.p.total_population(pending, garrisoned))
    }
    pub fn heroes(self, living: bool, requests: bool) -> i32 {
        let s = Decision::new(self.e);
        s.finish(Trace::Heroes, &[living as i32, requests as i32], self.p.num_heroes(living, requests))
    }
    pub fn apply(self, ty: i32, index: i32, lower: bool) {
        let s = Decision::new(self.e);
        self.p.apply_improvement(ty, index, lower);
        s.finish(Trace::Apply, &[ty, index, lower as i32], 0);
    }
}

/// Never hold the writer lock across player calls or the record commit.
struct Decision<'a, E: EconHost + ?Sized> {
    host: &'a mut E,
    outer: bool,
}

impl<'a, E: EconHost + ?Sized> Decision<'a, E> {
    fn new(host: &'a mut E) -> Self {
        let outer = host.enter_decision();
        Self { host, outer }
    }
}

impl<E: EconHost + ?Sized> Drop for Decision<'_, E> {
    fn drop(&mut self) {
        if self.outer {
            self.host.leave_decision();
        }
    }
}

impl<E: EconHost + ?Sized> Decision<'_, E> {
    fn explain(
        self,
        trace: Trace,
        args: &[i32],
        ok: bool,
        mut text: Option<&mut EeUWideStringObj>,
        why: Option<Rejection>,
    ) -> bool {
        if let (Some(slot), Some(reason)) = (text.as_deref_mut(), why) {
            self.host.reason_text(slot, Some(reason));
        }
        self.record(trace, args, ok.into(), text);
        ok
    }
    fn finish<R: Copy + Into<i32>>(self, trace: Trace, args: &[i32], result: R) -> R {
        self.record(trace, args, result.into(), None);
        result
    }
    fn record(self, trace: Trace, args: &[i32], result: i32, text: Option<&mut EeUWideStringObj>) {
        if !self.outer || !self.host.capturing() {
            return;
        }
        let (id, caps, population) = self.host.player_record();
        let mut out = Vec::with_capacity(args.len() + 10);
        out.extend([trace as i32, id]);
        out.extend_from_slice(args);
        out.push(result);
        out.push(text.map_or(-1, |slot| self.host.reason_text(slot, None)));
        out.extend_from_slice(&caps);
        out.push(population);
        self.host.commit(&out);
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::app::{capture, capture_record};
    use crate::units::player::{with_ref, EeUnitsPlayerRefs};

    struct PopulationLimit;

    impl crate::units::player::PlayerQuery for PopulationLimit {
        type Output = i32;
        fn read(self, world: &crate::World, player: u64) -> i32 {
            let fields = &world.player_by_handle(player).expect("live player").fields;
            let bonus = fields.mPopulationLimitBonus.wrapping_add(fields.mShareBonus);
            let limit = crate::world::WorldView::from_world(world).map_or(0, |view| view.player_population_limit());
            bonus.wrapping_add(limit as i32)
        }
    }

    pub struct GameEcon {
        refs: EeUnitsPlayerRefs,
        owner: Option<std::sync::Arc<capture::Recording>>,
    }

    impl EconHost for GameEcon {
        fn enter_decision(&mut self) -> bool {
            self.owner.as_ref().and_then(|o| o.with_economy(EconCapture::enter)).unwrap_or(false)
        }
        fn leave_decision(&mut self) {
            if let Some(owner) = &self.owner {
                owner.with_economy(EconCapture::leave);
            }
        }
        fn capturing(&mut self) -> bool {
            self.owner.as_ref().and_then(|o| o.with_economy(|c| c.on_tick_thread())).unwrap_or(false)
        }
        fn commit(&mut self, record: &[i32]) {
            let Some(owner) = self.owner.as_ref() else { return };
            let mut r = capture_record::Record::for_recording(u32::from_le_bytes(*b"PLEC"), owner.clone());
            for &v in record {
                r.i32(v);
            }
            r.commit();
        }
        fn node_id(&mut self, node: u64) -> i32 {
            crate::units::rec::with_node(node, |n| n.data().map(|_| n.id() as i32)).flatten().unwrap_or(-1)
        }
        fn class_type(&mut self, class: u64) -> u32 {
            crate::units::rec::with_class(class, |c| c.unit_class().fields.mUnitType as u32).unwrap_or(0)
        }
        fn unit_max_hit_points(&mut self, unit: u64) -> u32 {
            crate::world::RecordRead::scope(|t| {
                crate::units::rec::unit_view(t, unit).and_then(|u| u.stats()).map_or(0, |s| s.max_hit_points() as u32)
            })
        }
        fn unit_technology(&mut self, unit: u64) -> i32 {
            crate::units::rec::with_unit_class(unit, |_, c| c.fields.mTechnology as i32).unwrap_or(0)
        }
        fn unit_type(&mut self, unit: u64) -> u32 {
            crate::units::rec::with_unit_class(unit, |_, c| c.fields.mUnitType as u32).unwrap_or(0)
        }
        fn reason_text(&mut self, text: &mut EeUWideStringObj, reason: Option<Rejection>) -> i32 {
            let label = if let Some(rejection) = reason {
                let Some(bytes) = ee_base::util::strings::resource_string_for_get(rejection as u16) else {
                    ee_base::error::ee_error_record_native(1814);
                    return -1;
                };
                Some(bytes)
            } else {
                None
            };
            if let Some(bytes) = label {
                text.assign_bytes(&bytes[..bytes.len() - 1]);
            }
            text.length() as i32
        }
        fn player_record(&mut self) -> (i32, [i32; 5], i32) {
            crate::units::player::with_player(
                crate::units::player::PlayerLookup::SlotOf(self.refs.player as usize as u64),
                |pl| {
                    let mut caps = [0i32; 5];
                    for (i, c) in caps.iter_mut().enumerate() {
                        *c = pl.saved.mResourceCaps[i + 2] as i32;
                    }
                    (pl.raw_id() as i32, caps, pl.saved.mPopulationCount as i32)
                },
            )
            .unwrap_or((0, [0; 5], 0))
        }
    }
    impl EeUnitsPlayerRefs {
        pub fn economy<R>(&self, body: impl FnOnce(Economy<'_, '_, Self, GameEcon>) -> R) -> R {
            // The player can reenter economy code through a virtual call.
            // Retain only this session's writer across the decision, never
            // the player view or a lock on the recording.
            let owner = crate::units::rec::with_player(self.player as u64, |view| {
                view.player().recording().filter(|owner| owner.active()).cloned()
            })
            .flatten();
            let mut host = GameEcon { refs: *self, owner };
            with_ref(self, |p| body(Economy { p, e: &mut host }))
        }
        pub fn hero_count(&self, living: bool, requests: bool) -> i32 {
            let p = self.player as u64;
            if super::super::player_kind::is_computer(p) {
                return crate::cp::player_game::ee_cp_pl_hero_count(p, living, requests);
            }
            self.economy(|e| e.heroes(living, requests))
        }
        /// The computer player's cap may override the base limit.
        pub fn population_limit(&self, argument: i32) -> i32 {
            let p = self.player as u64;
            if super::super::player_kind::is_computer(p) {
                return crate::cp::player_game::ee_cp_pl_population_limit(p, argument);
            }
            self.base_population_limit()
        }
        pub(crate) fn base_population_limit(&self) -> i32 {
            self.read(PopulationLimit)
        }
        pub fn can_afford(&self, node: u64, unit_type: i32, count: i32) -> bool {
            let p = self.player as u64;
            if super::super::player_kind::is_computer(p) {
                return crate::cp::player_game::ee_cp_pl_can_afford(p, node, unit_type, count);
            }
            self.base_can_afford(node, unit_type, count)
        }
        pub fn base_can_afford(&self, node: u64, unit_type: i32, count: i32) -> bool {
            self.economy(|e| e.can_afford(node, (unit_type, count)))
        }
    }
}

#[cfg(test)]
#[path = "player_econ_tests.rs"]
mod tests;
