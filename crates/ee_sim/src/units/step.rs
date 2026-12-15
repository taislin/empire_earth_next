//! The smallest leaves of a unit's per-tick step (RUST_PLAN R5b.4 leaf 6, "the next three rounds" 1): the
//! countdowns a class's `Update` runs every tick (`EEComplexUnit::UpdateReloadTimer`, `UpdateTargetSearchTimer`,
//! `UpdateHealSearchTimer`, the rotting countdowns `UpdateRottingAwayTime` and `UpdateResourcesRotting`),
//! `EEUnitClass::RegeneratePower` and `UpdateCamouflageTimer`'s arithmetic (the timers as a decision whose events the
//! C++ applies: the mini map moves, the cloak chain's setters, the writes; the cloak fade), over the unit store's
//! record.
//!
//! Each leaf reads the unit's record and returns what the C++ writes back through the member's holder (which reports
//! it to the store again): no leaf writes the store itself, so the holder stays the one writer.
//!
//! Determinism (RUST_PLAN 2.1): the C++ `long` arithmetic as wrapping `i64` (the values are game milliseconds, far
//! from either width's limit, so 32 and 64-bit `long` agree); the heal timer's one `f32` subtraction and division in
//! the C++ order; no random draw.

use crate::units::store::EeUnitRecord;

/// `UpdateReloadTimer` / `UpdateTargetSearchTimer`: a timer above 0 counted down by the tick, not below 0; `None`
/// when it is not above 0 (the C++ returns without a write).
pub fn countdown(timer: i64, tick_ms: i64) -> Option<i64> {
    if timer <= 0 {
        return None;
    }
    Some(timer.wrapping_sub(tick_ms).max(0))
}

/// `UpdateHealSearchTimer`: seconds, counted down by `tick_time / 1000` (the tick in milliseconds as a float), not
/// below 0; `None` when it is not above 0 (NaN included, as the C++'s `!(v > 0)`).
pub fn heal_countdown(timer: f32, tick_time: f32) -> Option<f32> {
    // the C++'s `!(theValue > 0.0f)`: a NaN returns too
    if timer.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    let value = timer - tick_time / 1000.0f32;
    Some(if value < 0.0 { 0.0 } else { value })
}

/// The rotting countdown of a class's `Update` (`kActionUnitRotting`): the time left minus the tick, not below 0
/// (always written).
pub fn rot_countdown(time: i64, tick_ms: i64) -> i64 {
    time.wrapping_sub(tick_ms).max(0)
}

/// What `RegeneratePower` reads besides the unit's record: the unit's stats (`mStats->mPowerRegeneration`,
/// `->mPower`), the world's cinematic flag, the rules' interval and the tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsPowerIn {
    pub regeneration: i64,
    pub max_power: i64,
    pub in_cinematic: u8,
    pub interval: i64,
    pub tick_ms: i64,
}

/// What `RegeneratePower` writes: `write` 0 when it returns early (nothing written); else the power regeneration
/// timer, and the power when `set_power` is 1 (the timer ran out).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeUnitsPowerOut {
    pub write: u8,
    pub set_power: u8,
    pub power: i64,
    pub regen_timer: i64,
}

/// `EEUnitClass::RegeneratePower` over the unit's record (its power, its regeneration timer, whether it is built,
/// its class's land-building flag).
pub fn regenerate_power(r: &EeUnitRecord, inp: &EeUnitsPowerIn) -> EeUnitsPowerOut {
    let mut out = EeUnitsPowerOut::default();
    if inp.regeneration <= 0 || inp.in_cinematic != 0 || (r.land_building != 0 && r.built == 0) {
        return out;
    }
    out.write = 1;
    let mut remaining = r.power_regen_timer.wrapping_sub(inp.tick_ms);
    if remaining <= 0 {
        let mut value = inp.regeneration.wrapping_add(r.power);
        if value > inp.max_power {
            value = inp.max_power;
        }
        out.set_power = 1;
        out.power = value;
        remaining = inp.interval;
    }
    out.regen_timer = remaining;
    out
}

/// The leaves' reads of the store. A stepped unit can be out of the store (a killed unit leaves its player's list
/// before it leaves the stepped list: USCK counted up to 4 in seed 2's game), so the C++ hands the member's value
/// too: the record's is used when the record is that object's, and a record that differs from the member is
/// counted (`mismatches`: USCK adds them; the holders keep the two equal).
#[derive(Default, Debug)]
pub struct Reads {
    pub mismatches: u32,
    pub unrecorded: u32,
}

/// The record of `object` under `id`, if any.
pub(crate) fn record_of<S: crate::units::store::StoreLookup + ?Sized>(
    store: &mut S,
    id: u32,
    object: u64,
) -> Option<&EeUnitRecord> {
    store.get(id).filter(|r| r.object == object)
}

/// Both timers read the same unit before any callback can change it. Each
/// timer contributes separately to USCK, even when no write is needed.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct CombatWrites {
    pub reload: Option<i64>,
    pub target_search: Option<i64>,
}

pub(super) fn combat_countdowns<S: crate::units::store::StoreLookup + ?Sized>(
    store: &mut S,
    reads: &mut Reads,
    id: u32,
    object: u64,
    reload: i64,
    target_search: i64,
    tick_ms: i64,
) -> CombatWrites {
    let (reload, target_search) = match record_of(store, id, object) {
        Some(r) => {
            reads.mismatches += u32::from(r.reload_timer != reload);
            reads.mismatches += u32::from(r.target_search_timer != target_search);
            (r.reload_timer, r.target_search_timer)
        }
        None => {
            reads.unrecorded += 2;
            (reload, target_search)
        }
    };
    CombatWrites { reload: countdown(reload, tick_ms), target_search: countdown(target_search, tick_ms) }
}

/// `UpdateHealSearchTimer` over the store (`member` the C++ member's value).
pub fn step_heal<S: crate::units::store::StoreLookup + ?Sized>(
    store: &mut S,
    reads: &mut Reads,
    id: u32,
    object: u64,
    member: f32,
    tick_time: f32,
) -> Option<f32> {
    let timer = match record_of(store, id, object) {
        Some(r) => {
            reads.mismatches += u32::from(r.heal_search_timer != member.to_bits());
            f32::from_bits(r.heal_search_timer)
        }
        None => {
            reads.unrecorded += 1;
            member
        }
    };
    heal_countdown(timer, tick_time)
}

/// `RegeneratePower` over the store: `member` holds the C++ members' power, timer, built and land-building flags
/// (the record used instead when there is one).
pub fn step_power<S: crate::units::store::StoreLookup + ?Sized>(
    store: &mut S,
    reads: &mut Reads,
    id: u32,
    object: u64,
    member: &EeUnitRecord,
    inp: &EeUnitsPowerIn,
) -> EeUnitsPowerOut {
    match record_of(store, id, object) {
        Some(r) => {
            let same = r.power == member.power
                && r.power_regen_timer == member.power_regen_timer
                && r.built == member.built
                && r.land_building == member.land_building;
            reads.mismatches += u32::from(!same);
            regenerate_power(r, inp)
        }
        None => {
            reads.unrecorded += 1;
            regenerate_power(member, inp)
        }
    }
}

/// Unit identity, diagnostics and the mutable store belong to one transaction.
/// A step must finish before any gameplay callbacks can run.
pub(super) struct UnitStep<'w> {
    pub world: &'w mut crate::World,
    pub handle: u64,
    pub key: Option<crate::ids::UnitId>,
    pub id: u32,
    pub capture: bool,
}

impl<'w> UnitStep<'w> {
    pub(super) fn new(world: &'w mut crate::World, handle: u64, capture: bool) -> Self {
        let key = world.units().id_of_handle(handle);
        let id = key.and_then(|id| world.units().get(id)).map_or(0, |u| u.rts.mUnitID);
        Self { world, handle, key, id, capture }
    }

    pub(super) fn for_tick(world: &'w mut crate::World, handle: u64) -> Self {
        let capture = world.shared.recording.active();
        Self::new(world, handle, capture)
    }

    pub(super) fn live<R>(handle: u64, apply: impl FnOnce(UnitStep<'_>) -> R) -> R {
        crate::world::game_hooks::with_world_mut(|world| apply(UnitStep::for_tick(world, handle)))
    }
}

// ---- the eleventh round: the rotting countdowns, the camouflage timers, the cloak fade

/// The resources' rotting (`kActionResourcesRotting`): the time plus the tick; past 4 s the resource amount loses one
/// per whole 4 s (not below 0) and the time keeps the rest. Returns the time and, past 4 s, the amount.
pub fn resources_rot(time: i64, amount: i64, tick_ms: i64) -> (i64, Option<i64>) {
    let mut t = time.wrapping_add(tick_ms);
    let mut a = None;
    if t > 4000 {
        let mut v = amount.wrapping_sub(t / 4000);
        if v < 0 {
            v = 0;
        }
        a = Some(v);
        t %= 4000;
    }
    (t, a)
}

/// `UpdateRottingAwayTime` over the store (`member`: the C++ member's time): the new time.
pub fn step_rotting<S: crate::units::store::StoreLookup + ?Sized>(
    store: &mut S,
    reads: &mut Reads,
    id: u32,
    object: u64,
    member: i64,
    tick_ms: i64,
) -> i64 {
    let time = match record_of(store, id, object) {
        Some(r) => {
            reads.mismatches += u32::from(r.rotting_away_time != member);
            r.rotting_away_time
        }
        None => {
            reads.unrecorded += 1;
            member
        }
    };
    rot_countdown(time, tick_ms)
}

/// `UpdateResourcesRotting` over the store (`member_*`: the C++ members' time and resource amount).
pub fn step_resources_rotting<S: crate::units::store::StoreLookup + ?Sized>(
    store: &mut S,
    reads: &mut Reads,
    id: u32,
    object: u64,
    member_time: i64,
    member_amount: i64,
    tick_ms: i64,
) -> (i64, Option<i64>) {
    let (time, amount) = match record_of(store, id, object) {
        Some(r) => {
            reads.mismatches += u32::from(r.rotting_away_time != member_time || r.resource_amount != member_amount);
            (r.rotting_away_time, r.resource_amount)
        }
        None => {
            reads.unrecorded += 1;
            (member_time, member_amount)
        }
    };
    resources_rot(time, amount, tick_ms)
}

/// Changes applied in sequence. The minimap visibility check happens when
/// the event runs, so it sees any earlier changes to the cloak chains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CamouflageEvent {
    MapVisible(bool),
    Cloakable(bool),
    Cloaked(bool),
    Camouflaged(bool),
    Timer(u32),
    SecondTimer(u32),
}

impl CamouflageEvent {
    /// Original USTM capture words. Only a timer writes a second word.
    pub(crate) fn note_words(self) -> (u32, Option<u32>) {
        match self {
            Self::MapVisible(show) => (if show { 1 } else { 2 }, None),
            Self::Cloakable(on) => (3 + u32::from(on), None),
            Self::Cloaked(on) => (5 + u32::from(on), None),
            Self::Camouflaged(on) => (7 + u32::from(on), None),
            Self::Timer(value) => (9, Some(value)),
            Self::SecondTimer(value) => (10, Some(value)),
        }
    }
}

/// The original's `long theTime = <unsigned long> - gPhysics->mTickTimeMs` in the Windows build's 32-bit `long`s
/// (the unsigned difference, read signed).
fn left(timer: u32, tick_ms: i64) -> i32 {
    timer.wrapping_sub(tick_ms as u32) as i32
}

/// The losing of the camouflage without vital buildings (both blocks' first branch).
fn drop_camouflage(out: &mut Vec<CamouflageEvent>) {
    out.push(CamouflageEvent::MapVisible(true));
    out.push(CamouflageEvent::Cloakable(false));
    out.push(CamouflageEvent::Cloaked(false));
    out.push(CamouflageEvent::Timer(0));
    out.push(CamouflageEvent::SecondTimer(0));
}

/// `EEUnitClass::UpdateCamouflageTimer`'s timers (0x63978b's first part): the camouflage timer (its top bit the
/// camouflaged flag) counts down to the unit's camouflage, the second timer (`mU32C`) to its end; a player without
/// vital buildings loses both. `no_vital`: `mNumVitalBuildings < 1` (no event changes it). Returns the events in the
/// C++'s statement order.
pub fn camouflage(timer: u32, second: u32, no_vital: bool, tick_ms: i64) -> Vec<CamouflageEvent> {
    let mut out = Vec::new();
    let mut second = second;
    let remaining = timer & 0x7fff_ffff;
    if remaining > 0 {
        if no_vital {
            drop_camouflage(&mut out);
            second = 0;
        } else {
            let t = left(remaining, tick_ms);
            if t > 0 {
                out.push(CamouflageEvent::Timer(t as u32));
                out.push(CamouflageEvent::Camouflaged(false));
            } else {
                out.push(CamouflageEvent::Timer(0));
                out.push(CamouflageEvent::Camouflaged(true));
                out.push(CamouflageEvent::Cloakable(true));
                out.push(CamouflageEvent::Cloaked(true));
                out.push(CamouflageEvent::SecondTimer(0));
                out.push(CamouflageEvent::MapVisible(false));
                second = 0;
            }
        }
    }
    if second > 0 {
        if no_vital {
            drop_camouflage(&mut out);
        } else {
            let t = left(second, tick_ms);
            if t > 0 {
                out.push(CamouflageEvent::SecondTimer(t as u32));
            } else {
                out.push(CamouflageEvent::MapVisible(true));
                out.push(CamouflageEvent::SecondTimer(0));
                out.push(CamouflageEvent::Cloakable(false));
                out.push(CamouflageEvent::Cloaked(false));
            }
        }
    }
    out
}

/// `kCloakFadeMaxOpacity`, `kCloakFadeMinOpacity`, `kCloakFadeTime` (EEUnitClass.cpp 0x447ad4, 0x447ad8, 0x447ad0).
const CLOAK_FADE_MAX: f32 = 1.0;
const CLOAK_FADE_MIN: f32 = 0.6;
const CLOAK_FADE_TIME: f32 = 750.0;

/// `EEUnitClass::UpdateCamouflageTimer`'s cloak opacity (after `UpdateCloakDetection`): toward the maximum when not
/// cloaked, toward the minimum when cloaked, by `tick * range * rate` in the C++'s order; a powered capitol of the
/// local player's side with the cloaking calamity (`pulse`, the C++'s test) pulses with the game time instead.
#[allow(clippy::assign_op_pattern)] // the C++'s statements as written (`o = x + o`)
pub fn cloak_fade(opacity: f32, cloaked: bool, tick_time: f32, pulse: bool, game_time: i64) -> f32 {
    // the statics sCloakFadeRate (1 / kCloakFadeTime) and sCloakFadeOpacityRange (max - min), f32 as in the C++
    let rate = 1.0f32 / CLOAK_FADE_TIME;
    let range = CLOAK_FADE_MAX - CLOAK_FADE_MIN;
    let mut o = opacity;
    if !cloaked {
        if o < CLOAK_FADE_MAX {
            o = tick_time * range * rate + o;
        }
        if o > CLOAK_FADE_MAX {
            o = CLOAK_FADE_MAX;
        }
    } else {
        if o > CLOAK_FADE_MIN {
            o = o - tick_time * range * rate;
        }
        if o < CLOAK_FADE_MIN {
            o = CLOAK_FADE_MIN;
        }
    }
    if pulse {
        let mut t = game_time % 2000;
        if t >= 1000 {
            t = 1999 - t;
        }
        o = t as f32 * 0.000_333_333_33f32 + 0.2f32;
    }
    o
}

/// `UpdateCamouflageTimer`'s timers over the store (`member_timer`: the C++ member's camouflage timer; the second
/// timer is not in the store).
#[allow(clippy::too_many_arguments)]
pub fn step_camouflage<S: crate::units::store::StoreLookup + ?Sized>(
    store: &mut S,
    reads: &mut Reads,
    id: u32,
    object: u64,
    member_timer: u32,
    second: u32,
    no_vital: bool,
    tick_ms: i64,
) -> Vec<CamouflageEvent> {
    let timer = match record_of(store, id, object) {
        Some(r) => {
            reads.mismatches += u32::from(r.camouflage_timer != i64::from(member_timer));
            r.camouflage_timer as u32
        }
        None => {
            reads.unrecorded += 1;
            member_timer
        }
    };
    camouflage(timer, second, no_vital, tick_ms)
}

#[cfg(test)]
mod round11_tests {
    use super::*;

    #[test]
    fn resources_rot_by_whole_four_seconds() {
        assert_eq!(resources_rot(0, 50, 125), (125, None));
        assert_eq!(resources_rot(3875, 50, 125), (4000, None));
        assert_eq!(resources_rot(3900, 50, 125), (25, Some(49)));
        assert_eq!(resources_rot(8000, 50, 125), (125, Some(48)));
        assert_eq!(resources_rot(3900, 0, 125), (25, Some(0)));
    }

    #[test]
    fn the_rotting_leaves_read_the_record() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        s.insert(EeUnitRecord {
            id: 3,
            object: 0x30,
            rotting_away_time: 1000,
            resource_amount: 7,
            ..Default::default()
        });
        let mut reads = Reads::default();
        assert_eq!(step_rotting(&mut s, &mut reads, 3, 0x30, 1000, 125), 875);
        assert_eq!(step_rotting(&mut s, &mut reads, 3, 0x30, 50, 125), 875);
        assert_eq!(reads.mismatches, 1);
        assert_eq!(step_rotting(&mut s, &mut reads, 4, 0x40, 50, 125), 0);
        assert_eq!(reads.unrecorded, 1);
        assert_eq!(step_resources_rotting(&mut s, &mut reads, 3, 0x30, 1000, 7, 3125), (125, Some(6)));
    }

    fn codes(v: &[CamouflageEvent]) -> Vec<(u32, u32)> {
        v.iter()
            .map(|e| {
                let (code, value) = e.note_words();
                (code, value.unwrap_or_default())
            })
            .collect()
    }

    #[test]
    fn camouflage_counts_down_then_cloaks() {
        assert!(camouflage(0, 0, false, 125).is_empty());
        // the camouflaged bit alone is no time
        assert!(camouflage(0x8000_0000, 0, true, 125).is_empty());
        assert_eq!(codes(&camouflage(1000, 0, false, 125)), vec![(9, 875), (7, 0)]);
        assert_eq!(codes(&camouflage(0x8000_0000 | 1000, 0, false, 125)), vec![(9, 875), (7, 0)]);
        // ran out: camouflaged, cloaked, the second timer cleared, hidden from the mini map
        assert_eq!(codes(&camouflage(125, 500, false, 125)), vec![(9, 0), (8, 0), (4, 0), (6, 0), (10, 0), (2, 0)]);
    }

    #[test]
    fn camouflage_is_lost_without_vital_buildings() {
        assert_eq!(codes(&camouflage(1000, 0, true, 125)), vec![(1, 0), (3, 0), (5, 0), (9, 0), (10, 0)]);
        // both timers: the first block clears the second, so the second block does nothing
        assert_eq!(codes(&camouflage(1000, 700, true, 125)), vec![(1, 0), (3, 0), (5, 0), (9, 0), (10, 0)]);
        assert_eq!(codes(&camouflage(0, 700, true, 125)), vec![(1, 0), (3, 0), (5, 0), (9, 0), (10, 0)]);
    }

    #[test]
    fn the_second_timer_ends_the_cloak() {
        assert_eq!(codes(&camouflage(0, 700, false, 125)), vec![(10, 575)]);
        assert_eq!(codes(&camouflage(0, 100, false, 125)), vec![(1, 0), (10, 0), (3, 0), (5, 0)]);
        // a second timer past 2^31 reads negative in the 32-bit long: it ends
        assert_eq!(codes(&camouflage(0, 0x9000_0000, false, 125)), vec![(1, 0), (10, 0), (3, 0), (5, 0)]);
    }

    #[test]
    fn the_cloak_fades_in_the_cs_float_order() {
        let rate = 1.0f32 / 750.0f32;
        let range = 1.0f32 - 0.6f32;
        let want = 125.0f32 * range * rate + 0.7f32;
        assert_eq!(cloak_fade(0.7, false, 125.0, false, 0).to_bits(), want.to_bits());
        assert_eq!(cloak_fade(0.99, false, 125.0, false, 0), 1.0);
        let want = 0.9f32 - 125.0f32 * range * rate;
        assert_eq!(cloak_fade(0.9, true, 125.0, false, 0).to_bits(), want.to_bits());
        assert_eq!(cloak_fade(0.61, true, 125.0, false, 0), 0.6);
        // the capitol's pulse: a triangle over 2 s
        assert_eq!(
            cloak_fade(0.7, true, 125.0, true, 4500).to_bits(),
            (500.0f32 * 0.000_333_333_33f32 + 0.2).to_bits()
        );
        assert_eq!(
            cloak_fade(0.7, true, 125.0, true, 5500).to_bits(),
            (499.0f32 * 0.000_333_333_33f32 + 0.2).to_bits()
        );
    }

    #[test]
    fn the_camouflage_leaf_reads_the_record() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        s.insert(EeUnitRecord { id: 5, object: 0x50, camouflage_timer: 1000, ..Default::default() });
        let mut reads = Reads::default();
        assert_eq!(codes(&step_camouflage(&mut s, &mut reads, 5, 0x50, 1000, 0, false, 125)), vec![(9, 875), (7, 0)]);
        assert_eq!((reads.mismatches, reads.unrecorded), (0, 0));
        let mut world = crate::World::new();
        let events = world
            .with_unit_store_ctx(|s, d| step_camouflage(s, &mut d.unit_notes().reads, 9, 0x90, 1000, 0, true, 125));
        assert_eq!(world.shared.recording.unit_notes().reads.unrecorded, 1);
        assert_eq!(events.len(), 5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_leaves_read_the_record_and_count_differences() {
        let mut world = crate::World::new();
        let (mut s, _) = world.unit_store_parts();
        s.insert(EeUnitRecord {
            id: 7,
            object: 0x70,
            reload_timer: 500,
            target_search_timer: 0,
            heal_search_timer: 1.0f32.to_bits(),
            power: 10,
            power_regen_timer: 100,
            built: 1,
            ..Default::default()
        });
        let mut reads = Reads::default();
        let writes = CombatWrites { reload: Some(375), target_search: None };
        assert_eq!(combat_countdowns(&mut s, &mut reads, 7, 0x70, 500, 0, 125), writes);
        assert_eq!((reads.mismatches, reads.unrecorded), (0, 0));
        assert_eq!(combat_countdowns(&mut s, &mut reads, 7, 0x70, 900, 0, 125), writes);
        assert_eq!(reads.mismatches, 1);
        // A recycled ID or a missing record falls back to both live members.
        assert_eq!(
            combat_countdowns(&mut s, &mut reads, 7, 0x99, 900, 100, 125),
            CombatWrites { reload: Some(775), target_search: Some(0) }
        );
        assert_eq!(
            combat_countdowns(&mut s, &mut reads, 8, 0x80, 50, 0, 125),
            CombatWrites { reload: Some(0), target_search: None }
        );
        assert_eq!(reads.unrecorded, 4);
        assert_eq!(step_heal(&mut s, &mut reads, 7, 0x70, 1.0, 125.0), Some(1.0 - 125.0 / 1000.0));
        let inp = EeUnitsPowerIn { regeneration: 5, max_power: 100, in_cinematic: 0, interval: 5000, tick_ms: 125 };
        let member = EeUnitRecord { power: 10, power_regen_timer: 100, built: 1, ..Default::default() };
        let o = step_power(&mut s, &mut reads, 7, 0x70, &member, &inp);
        assert_eq!((o.write, o.set_power, o.power, o.regen_timer), (1, 1, 15, 5000));
        assert_eq!(reads.mismatches, 1);
    }

    #[test]
    fn combat_timers_share_one_record_refresh() {
        struct Probe {
            record: EeUnitRecord,
            reads: usize,
        }
        impl crate::units::store::StoreLookup for Probe {
            fn get(&mut self, id: u32) -> Option<&EeUnitRecord> {
                self.reads += 1;
                (self.record.id == id).then_some(&self.record)
            }
            fn by_object(&mut self, _: u64) -> Option<&EeUnitRecord> {
                unreachable!()
            }
        }
        let mut probe = Probe {
            record: EeUnitRecord {
                id: 7,
                object: 0x70,
                reload_timer: 0,
                target_search_timer: 350,
                ..Default::default()
            },
            reads: 0,
        };
        let mut reads = Reads::default();
        assert_eq!(
            combat_countdowns(&mut probe, &mut reads, 7, 0x70, 125, 0, 100),
            CombatWrites { reload: None, target_search: Some(250) }
        );
        assert_eq!((probe.reads, reads.mismatches, reads.unrecorded), (1, 2, 0));
    }

    #[test]
    fn countdowns_stop_at_zero_and_skip_idle_timers() {
        assert_eq!(countdown(0, 125), None);
        assert_eq!(countdown(-5, 125), None);
        assert_eq!(countdown(1000, 125), Some(875));
        assert_eq!(countdown(100, 125), Some(0));
        assert_eq!(countdown(125, 125), Some(0));
        assert_eq!(rot_countdown(0, 125), 0);
        assert_eq!(rot_countdown(300, 125), 175);
        assert_eq!(rot_countdown(-7, 125), 0);
    }

    #[test]
    fn the_heal_timer_counts_seconds_in_the_cs_float_order() {
        assert_eq!(heal_countdown(0.0, 125.0), None);
        assert_eq!(heal_countdown(-0.0, 125.0), None);
        assert_eq!(heal_countdown(f32::NAN, 125.0), None);
        // 2.0 - 125/1000 in f32: the division first, then the subtraction
        let want = 2.0f32 - 125.0f32 / 1000.0f32;
        assert_eq!(heal_countdown(2.0, 125.0).unwrap().to_bits(), want.to_bits());
        assert_eq!(heal_countdown(0.1, 125.0), Some(0.0));
        // a tick that is not a whole millisecond (mTickTime is a float)
        let want = 0.7f32 - 124.99f32 / 1000.0f32;
        assert_eq!(heal_countdown(0.7, 124.99).unwrap().to_bits(), want.to_bits());
    }

    fn unit(power: i64, timer: i64) -> EeUnitRecord {
        EeUnitRecord { power, power_regen_timer: timer, built: 1, ..Default::default() }
    }

    #[test]
    fn regenerate_power_follows_the_originals_branches() {
        let inp = EeUnitsPowerIn { regeneration: 5, max_power: 100, in_cinematic: 0, interval: 5000, tick_ms: 125 };
        // the timer runs
        let o = regenerate_power(&unit(40, 1000), &inp);
        assert_eq!((o.write, o.set_power, o.regen_timer), (1, 0, 875));
        // it runs out: the power up by the rate, the timer back to the interval
        let o = regenerate_power(&unit(40, 125), &inp);
        assert_eq!((o.write, o.set_power, o.power, o.regen_timer), (1, 1, 45, 5000));
        // capped at the maximum (even from above it)
        let o = regenerate_power(&unit(98, 0), &inp);
        assert_eq!((o.set_power, o.power), (1, 100));
        let o = regenerate_power(&unit(130, -50), &inp);
        assert_eq!((o.set_power, o.power), (1, 100));
        // no regeneration, a cinematic, an unbuilt land building: nothing written
        let none = EeUnitsPowerOut::default();
        assert_eq!(regenerate_power(&unit(40, 1000), &EeUnitsPowerIn { regeneration: 0, ..inp }), none);
        assert_eq!(regenerate_power(&unit(40, 1000), &EeUnitsPowerIn { in_cinematic: 1, ..inp }), none);
        let site = EeUnitRecord { land_building: 1, built: 0, ..unit(40, 1000) };
        assert_eq!(regenerate_power(&site, &inp), none);
        // a built land building regenerates
        let built = EeUnitRecord { land_building: 1, ..unit(40, 1000) };
        assert_eq!(regenerate_power(&built, &inp).write, 1);
    }
}
