//! The player's economy and improvement decisions as `EEPlayer`'s members call them, each with its TEST ONLY PLEC
//! record (the world lane, round 2: were EEPlayer.cpp's members over `EEPlayerEconScope`): the outermost decision on
//! the thread that runs the players' ticks (the PLST capture's) records its kind, the
//! player's id, its arguments, its result, its reason text's length (-1 without one), then the player's resources
//! and population after it. A decision another one calls (`CanAffordScaled` inside `CanAffordRepair`) is not
//! recorded. The decisions are player.rs's and player_units.rs's.

#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use std::collections::HashSet;
use std::thread::{self, ThreadId};

use crate::units::player::{Player, PlayerHost};

/// The decisions (the record's kind): the C++ member each stands for.
pub const EE_UNITS_ECON_CAN_PRODUCE: u32 = 1;
pub const EE_UNITS_ECON_CAN_AFFORD: u32 = 2;
pub const EE_UNITS_ECON_CAN_AFFORD_SCALED: u32 = 3;
pub const EE_UNITS_ECON_PAY: u32 = 6;
pub const EE_UNITS_ECON_PAY_IMPROVEMENT: u32 = 7;
pub const EE_UNITS_ECON_REFUND_TECHNOLOGY: u32 = 8;
pub const EE_UNITS_ECON_CAN_BUY: u32 = 10;
pub const EE_UNITS_ECON_CAN_IMPROVE: u32 = 11;
pub const EE_UNITS_ECON_IS_IMPROVEMENT_MAXED: u32 = 12;
pub const EE_UNITS_ECON_IMPROVEMENT_LEVEL: u32 = 13;
pub const EE_UNITS_ECON_COUNT_QUEUED: u32 = 14;
pub const EE_UNITS_ECON_ADVANCE_IMPROVEMENT: u32 = 15;
pub const EE_UNITS_ECON_QUEUE_IMPROVEMENT: u32 = 16;
pub const EE_UNITS_ECON_REMOVE_QUEUED: u32 = 17;
pub const EE_UNITS_ECON_CAN_AFFORD_REPAIR: u32 = 18;
pub const EE_UNITS_ECON_TOTAL_POPULATION: u32 = 19;
pub const EE_UNITS_ECON_NUM_HEROES: u32 = 21;
pub const EE_UNITS_ECON_APPLY_IMPROVEMENT: u32 = 22;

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

/// One decision's arguments (the members' own, in their order) and what the record reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EconArgs {
    /// a tech node, a unit class, or the repaired unit (the operation's object)
    pub object: u64,
    pub a: i64,
    pub b: i64,
    pub c: i64,
    pub d: i64,
    pub e: i64,
    pub f: f32,
    /// the reason text (a `UWideString*`, 0 none)
    pub text: u64,
}

/// The C++ the decisions read beyond the player's host.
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
    fn class_type(&mut self, class: u64) -> i64;
    /// a unit's `mStats->mMaxHitPoints`, `mUnitClass->GetTechnology()`, `mUnitClass->GetUnitType()`
    fn unit_max_hit_points(&mut self, unit: u64) -> u32;
    fn unit_technology(&mut self, unit: u64) -> i32;
    fn unit_type(&mut self, unit: u64) -> i64;
    /// a `UWideString`'s `GetLength()`
    fn text_length(&mut self, text: u64) -> i32;
    /// the player's id, resources 2..6 and population
    fn player_record(&mut self) -> (i32, [i32; 5], i32);
    /// player_units.rs's `ee_units_player_units(what, 0, a, b)` and `ee_units_player_apply_improvement`
    fn units(&mut self, what: u32, a: bool, b: bool) -> i32;
    fn apply_improvement(&mut self, unit_type: i32, improvement: i32, lower: bool);
}

fn bits(f: f32) -> i64 {
    f.to_bits() as i32 as i64
}

/// The decision `kind` over the player `p` (player.rs's), its record's arguments and its result.
pub fn decide<H: PlayerHost + ?Sized, E: EconHost + ?Sized>(
    p: &mut Player<H>,
    e: &mut E,
    kind: u32,
    x: &EconArgs,
) -> (i64, Vec<i64>) {
    let node = x.object as i64;
    let flag = |v: i64| v != 0;
    let r = |v: bool| i64::from(v);
    let ut = x.a as u32;
    let imp = x.b as i32;
    match kind {
        EE_UNITS_ECON_CAN_PRODUCE => (
            r(p.can_produce(x.a as i32, x.b as i32, x.c as i32, flag(x.d), x.e as i32, x.text as i64)),
            vec![x.a, x.b, x.c, x.d, x.e, r(x.text != 0)],
        ),
        EE_UNITS_ECON_CAN_AFFORD => {
            let id = e.node_id(x.object) as i64;
            (r(p.can_afford(node, x.a as i32, x.b as i32)), vec![id, x.a, x.b])
        }
        EE_UNITS_ECON_CAN_AFFORD_SCALED => {
            let id = e.node_id(x.object) as i64;
            (r(p.can_afford_scaled(node, x.a as i32, x.f, x.b as i32)), vec![id, x.a, bits(x.f), x.b])
        }
        EE_UNITS_ECON_PAY => {
            p.pay(node, x.a as i32, x.f);
            (0, vec![e.node_id(x.object) as i64, x.a, bits(x.f)])
        }
        EE_UNITS_ECON_PAY_IMPROVEMENT => {
            let class_type = if x.object != 0 { e.class_type(x.object) } else { -1 };
            if x.object != 0 {
                p.pay_improvement(class_type as u32, x.a as i32);
            }
            (0, vec![class_type as i32 as i64, x.a])
        }
        EE_UNITS_ECON_REFUND_TECHNOLOGY => {
            p.refund_technology(node, x.a as i32, x.f);
            (0, vec![e.node_id(x.object) as i64, x.a, bits(x.f)])
        }
        EE_UNITS_ECON_CAN_BUY => (r(p.can_buy(ut, imp, x.text as i64)), vec![x.a, x.b, r(x.text != 0)]),
        // (the reason is recorded, never written: the original passed none on)
        EE_UNITS_ECON_CAN_IMPROVE => (r(p.can_improve(ut, imp)), vec![x.a, x.b, r(x.text != 0)]),
        EE_UNITS_ECON_IS_IMPROVEMENT_MAXED => (r(p.is_improvement_maxed(ut, imp)), vec![x.a, x.b]),
        EE_UNITS_ECON_IMPROVEMENT_LEVEL => (p.level(ut, imp) as i64, vec![x.a, x.b]),
        EE_UNITS_ECON_COUNT_QUEUED => (p.count_queued(ut, imp) as i64, vec![x.a, x.b]),
        EE_UNITS_ECON_ADVANCE_IMPROVEMENT => (r(p.advance(ut)), vec![x.a]),
        EE_UNITS_ECON_QUEUE_IMPROVEMENT => {
            p.queue_improvement(ut, x.b as u32, flag(x.c), flag(x.d));
            (0, vec![x.a, x.b, x.c, x.d])
        }
        EE_UNITS_ECON_REMOVE_QUEUED => {
            p.remove_queued(ut, imp, flag(x.c));
            (0, vec![x.a, x.b, x.c])
        }
        EE_UNITS_ECON_CAN_AFFORD_REPAIR => {
            let (unit, other) = (x.object, x.a as u64);
            let maximum = e.unit_max_hit_points(unit);
            let tech = e.unit_technology(unit);
            let node = p.node(tech);
            let other_type = e.unit_type(other);
            let scale = (x.b as u32) as f32 / maximum as f32;
            let result = p.can_afford_scaled(node, other_type as i32, scale, 1);
            (r(result), vec![e.unit_type(unit), other_type, x.b])
        }
        EE_UNITS_ECON_TOTAL_POPULATION => (e.units(6, flag(x.a), flag(x.b)) as i64, vec![x.a, x.b]),
        EE_UNITS_ECON_NUM_HEROES => (e.units(11, flag(x.a), flag(x.b)) as i64, vec![x.a, x.b]),
        EE_UNITS_ECON_APPLY_IMPROVEMENT => {
            e.apply_improvement(x.a as i32, x.b as i32, flag(x.c));
            (0, vec![x.a, x.b, x.c])
        }
        _ => (0, Vec::new()),
    }
}

/// The record's fields after the decision (PLEC: kind, the player's id, the arguments, the result, the text's
/// length, the resources 2..6, the population), when it is the outermost one on the ticks' thread.
pub fn record<E: EconHost + ?Sized>(e: &mut E, outer: bool, kind: u32, args: &[i64], result: i64, text: u64) {
    if !outer || !e.capturing() {
        return;
    }
    let (id, caps, population) = e.player_record();
    let mut out = vec![kind as i32, id];
    out.extend(args.iter().map(|&a| a as i32));
    out.push(result as i32);
    out.push(if text != 0 { e.text_length(text) } else { -1 });
    out.extend_from_slice(&caps);
    out.push(population);
    e.commit(&out);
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

/// Runs decision `kind` and records it when it owns the outer scope.
pub fn run<H: PlayerHost + ?Sized, E: EconHost + ?Sized>(p: &mut Player<H>, e: &mut E, kind: u32, x: &EconArgs) -> i64 {
    let scope = Decision::new(e);
    let (result, args) = decide(p, scope.host, kind, x);
    // (the text the record measures: CanBuy's, CanProduce's and CanImprove's)
    let text = match kind {
        EE_UNITS_ECON_CAN_BUY | EE_UNITS_ECON_CAN_PRODUCE | EE_UNITS_ECON_CAN_IMPROVE => x.text,
        _ => 0,
    };
    record(scope.host, scope.outer, kind, &args, result, text);
    result
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use crate::app::{capture, capture_record};
    use crate::units::player::{with_ref, EeUnitsPlayerRefs};
    use std::ffi::c_void;

    struct GameEcon {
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
        fn class_type(&mut self, class: u64) -> i64 {
            crate::units::rec::with_class(class, |c| c.unit_class().fields.mUnitType as u32 as i64).unwrap_or(0)
        }
        fn unit_max_hit_points(&mut self, unit: u64) -> u32 {
            crate::units::rec::with_read(|t| {
                crate::units::rec::unit_view(t, unit).and_then(|u| u.stats()).map_or(0, |s| s.max_hit_points() as u32)
            })
        }
        fn unit_technology(&mut self, unit: u64) -> i32 {
            crate::units::rec::with_unit_class(unit, |_, c| c.fields.mTechnology as i32).unwrap_or(0)
        }
        fn unit_type(&mut self, unit: u64) -> i64 {
            crate::units::rec::with_unit_class(unit, |_, c| c.fields.mUnitType as u32 as i64).unwrap_or(0)
        }
        fn text_length(&mut self, text: u64) -> i32 {
            // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
            unsafe { crate::world::view::Record::<ee_base::ustring::EeUWideStringObj>::at_offset(text as usize, 0) }
                .get()
                .length() as i32
        }
        fn player_record(&mut self) -> (i32, [i32; 5], i32) {
            crate::units::rec::with_player_ref(self.refs.player as usize as u64, |pl| {
                let mut caps = [0i32; 5];
                for (i, c) in caps.iter_mut().enumerate() {
                    *c = pl.saved.mResourceCaps[i + 2] as i32;
                }
                (pl.raw_id() as i32, caps, pl.saved.mPopulationCount as i32)
            })
            .unwrap_or((0, [0; 5], 0))
        }
        fn units(&mut self, what: u32, a: bool, b: bool) -> i32 {
            crate::units::player_units::run_units(&self.refs, what, 0, (a, b))
        }
        fn apply_improvement(&mut self, unit_type: i32, improvement: i32, lower: bool) {
            crate::units::player_units::apply_improvement(&self.refs, unit_type, improvement, lower);
        }
    }

    /// Safe internal entry for `ee_units_player_econ`.
    pub(crate) fn run_econ(r: &EeUnitsPlayerRefs, action: u32, x: &EconArgs) -> i64 {
        let mut host = GameEcon { refs: *r, owner: capture::active_recording() };
        with_ref(r, |p| run(p, &mut host, action, x))
    }

    /// The member `kind` (`EE_UNITS_ECON_*`) of the player of `refs` with its arguments (see [`decide`]).
    #[allow(clippy::too_many_arguments)]
    pub fn ee_units_player_econ(
        refs: &EeUnitsPlayerRefs,
        kind: u32,
        object: *mut c_void,
        a: i64,
        b: i64,
        c: i64,
        d: i64,
        e: i64,
        f: f32,
        text: *mut c_void,
    ) -> i64 {
        let x = EconArgs { object: object as u64, a, b, c, d, e, f, text: text as u64 };
        run_econ(refs, kind, &x)
    }

    /// EEPlayer's virtuals GetHeroCount, GetPopulationLimit, CanAfford and ScaleCost (`op` the player host's
    /// operation: HERO_COUNT `a`, `b` the two flags; POPULATION_LIMIT `a` the argument; CAN_AFFORD `object` the node,
    /// `a` the unit type, `b` the count; SCALE_COST `a` the cost): EEComputerPlayer's overrides (cp player_game.rs)
    /// when the player is a computer player (`mComputerPlayer` set), else, or with `base` (`EEPlayer::CanAfford`'s
    /// qualified calls), EEPlayer's own.
    pub fn ee_units_player_virtual(
        refs: &EeUnitsPlayerRefs,
        op: i32,
        object: *mut c_void,
        a: i64,
        b: i64,
        base: bool,
    ) -> i64 {
        use crate::cp::player_game as cp;
        use crate::units::player::{
            EE_UNITS_PLAYER_CAN_AFFORD, EE_UNITS_PLAYER_HERO_COUNT, EE_UNITS_PLAYER_POPULATION_LIMIT,
        };
        let p = refs.player as u64;
        let computer = !base && crate::units::player_kind::is_computer(p);
        let econ = |kind: u32| ee_units_player_econ(refs, kind, object, a, b, 0, 0, 0, 0.0, std::ptr::null_mut());
        match op {
            EE_UNITS_PLAYER_HERO_COUNT if computer => cp::ee_cp_pl_hero_count(p, a != 0, b != 0) as i64,
            EE_UNITS_PLAYER_HERO_COUNT => econ(EE_UNITS_ECON_NUM_HEROES) as i32 as i64,
            EE_UNITS_PLAYER_POPULATION_LIMIT if computer => cp::ee_cp_pl_population_limit(p, a as i32) as i64,
            EE_UNITS_PLAYER_POPULATION_LIMIT => {
                // mPopulationLimitBonus + mShareBonus + gWorld.mPlayerPopulationLimit
                let bonus = with_ref(refs, |pl| pl.fields_ref(|f| f.mPopulationLimitBonus.wrapping_add(f.mShareBonus)));
                let t = crate::units::rec::read_token();
                let world = crate::world::WorldView::global(&t).map_or(0, |w| w.player_population_limit());
                bonus.wrapping_add(world as i32) as i64
            }
            EE_UNITS_PLAYER_CAN_AFFORD if computer => {
                i64::from(cp::ee_cp_pl_can_afford(p, object as u64, a as i32, b as i32))
            }
            EE_UNITS_PLAYER_CAN_AFFORD => i64::from(econ(EE_UNITS_ECON_CAN_AFFORD) != 0),
            // SCALE_COST
            _ if computer => crate::units::host_fwd::with_player(p, |pl| {
                pl.computer.as_deref().map_or(a, |cp| cp.fields.scale_cost(a as i32) as i64)
            })
            .unwrap_or(a),
            _ => a,
        }
    }
}

#[cfg(not(test))]
pub use game::ee_units_player_virtual;

#[cfg(test)]
#[path = "player_econ_tests.rs"]
mod tests;
