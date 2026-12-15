//! TEST ONLY: the combat formulas' sweep of the simulation capture (was EESim.cpp's `EECombatCaptureSweep`; the
//! formulas are ee_sim::combat's). The computer players' games never regenerate, heal or convert, and seldom test the
//! range to hit, so with EE_SIM_CAPTURE on, every five game minutes, this calls those formulas (and the reach and
//! damage effect tests) over each player's newest 64 living units and their neighbours: real stats, distances and
//! timers, plus fixed variations. It reads the world through the views and writes nothing back; each call's record
//! is the C++ wrappers' (ee/EECombatFormulas.h: the tag, the input's bytes, the output's).
//!
//! `EECanHeal` (CBCH: no game heals) runs over each pair both ways, a unit and itself, and a unit and the previous
//! player's newest unit. Reads of positions and upgrade links end before recording the next formula.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use ee_sim::app::capture;
use ee_sim::combat::captured::CaptureBytes;
use ee_sim::combat::*;
use ee_sim::world::{UnitView, WorldView};

use crate::gamecpp::records::{read_unit_in, UnitKey};

/// Physics timing, rules and conversion cost for this sweep.
#[derive(Clone, Copy)]
pub struct EeSimDriverCombatSweep<'a> {
    pub recording: &'a capture::Recording,
    /// `gPhysics->mTickTimeMs`
    pub tick_ms: i32,
    /// `gPhysics->mTickSeconds`
    pub tick_seconds: f32,
    /// `EEGetRules().mCombat.mRegenerationInterval`
    pub regeneration_interval: i32,
    /// `gWorldTable.GetLongValue(kWorldConversionFaithCost)`
    pub conversion_faith_cost: i32,
}

fn tag(name: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*name)
}

fn payload(input: &impl CaptureBytes, output: &impl CaptureBytes) -> Vec<u8> {
    let mut out = Vec::with_capacity(std::mem::size_of_val(input) + std::mem::size_of_val(output));
    input.write_capture_bytes(&mut out);
    output.write_capture_bytes(&mut out);
    out
}

impl EeSimDriverCombatSweep<'_> {
    /// One call's record, as `EECombatCapture` writes it.
    fn record(&self, name: &[u8; 4], input: &impl CaptureBytes, output: &impl CaptureBytes) {
        self.recording.commit(tag(name), &payload(input, output));
    }
}

/// `EEUnit::DistanceSquaredTo`: the squared map distance, y difference first.
pub fn distance_squared(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dy = a[1] - b[1];
    let dx = a[0] - b[0];
    dx * dx + dy * dy
}

/// The formulas over two complex units. Resolve both classes before invoking
/// the heal checks. Each check emits its own capture record.
fn pair(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    i: &EeSimDriverCombatSweep<'_>,
    a: UnitView,
    b: UnitView,
    other: Option<u64>,
) {
    use ee_sim::units::uu_fill::game::ee_units_lf_can_heal;
    let (Some(s), Some(t)) = (a.stats(), b.stats()) else { return };
    let Some(id) = a.unit_id() else { return };
    let Some((ac, bc)) = read_unit_in(owner, UnitKey::Id(id), |w, _| Some((a.class_in(w)?, b.class_in(w)?))) else {
        return;
    };
    ee_units_lf_can_heal(a.handle(), b.handle());
    ee_units_lf_can_heal(b.handle(), a.handle());
    ee_units_lf_can_heal(a.handle(), a.handle());
    if let Some(o) = other {
        ee_units_lf_can_heal(a.handle(), o);
    }
    let sf = &s.upgrade().fields;
    let tf = &t.upgrade().fields;
    let af = &ac.unit_class().fields;
    let bf = &bc.unit_class().fields;
    let hit_points = a.hit_points() as i32;
    let max = s.max_hit_points() as i32;
    let complex = a.complex_fields();
    let regeneration_timer: i32 = complex.mRegenerationTimer;
    let work_timer: i32 = complex.mWorkTimer;
    let regeneration: i32 = sf.mRegeneration;
    let timers = [regeneration_timer as i32, 0, i.tick_ms, 1000];
    let hits = [hit_points, 0, max, max / 3 + 1];
    for timer_val in timers {
        let t_in = EeCombatTimerIn { timer: timer_val, tick_ms: i.tick_ms, interval: i.regeneration_interval };
        i.record(b"CBTM", &t_in, &timer(&t_in));
        for hp in hits {
            let mut r = EeCombatRegenerateIn {
                timer: timer_val,
                tick_ms: i.tick_ms,
                hit_points: hp,
                regeneration,
                max_hit_points: max,
                interval: i.regeneration_interval,
            };
            i.record(b"CBRG", &r, &regenerate(&r));
            r.regeneration = 3;
            i.record(b"CBRG", &r, &regenerate(&r));
        }
    }
    let healing: i32 = tf.mHealingPoints;
    let t_max = t.max_hit_points() as i32;
    for hp in hits {
        let mut heal_in = EeCombatHealIn { hit_points: hp, healing, max_hit_points: max };
        i.record(b"CBHL", &heal_in, &heal(&heal_in));
        heal_in.healing = 7;
        i.record(b"CBHL", &heal_in, &heal(&heal_in));
        let e = EeCombatDamageEffectIn {
            old_hit_points: hp,
            hit_points: hp.wrapping_sub(t_max / 4),
            max_hit_points: max,
            threshold: 0.5,
        };
        i.record(b"CBDE", &e, &damage_effect(&e));
    }
    for elapsed in [0u32, 900, 999, 1000] {
        let mut step = EeCombatHealStepIn { elapsed, tick_ms: i.tick_ms };
        i.record(b"CBHS", &step, &heal_step(&step));
        step.tick_ms = 0;
        i.record(b"CBHS", &step, &heal_step(&step));
    }
    let power: i32 = sf.mPower;
    let cost = EeCombatConversionCostIn { cost: i.conversion_faith_cost, power };
    i.record(b"CBCC", &cost, &conversion_cost(&cost));
    let resistance: f32 = tf.mConversionResistance;
    let rate: f32 = sf.mConversionRate;
    let factor: f32 = b.player().map(|p| p.player().fields.mConversionFactor).unwrap_or(0.0);
    for work in [work_timer, 950, 999, -5] {
        for adaptation in 0..2 {
            let mut v = EeCombatConversionIn {
                work_timer: work,
                tick_seconds: i.tick_seconds,
                resistance,
                adaptation,
                rate,
                factor,
            };
            i.record(b"CBCV", &v, &conversion(&v));
            v.resistance = 1.0;
            v.rate = 0.4;
            i.record(b"CBCV", &v, &conversion(&v));
        }
    }
    let distance = distance_squared(a.location(), b.location());
    let heal_range: f32 = af.mHealRange;
    let range_val: f32 = sf.mRange;
    for r in [heal_range, range_val] {
        i.record(b"CBHR", &[distance, r], &within_range(distance, r));
    }
    let b_inner: f32 = bf.mInnerCollisionSphere;
    for crusader in 0..2 {
        let g = EeCombatRangeIn {
            range: range_val,
            heal_range,
            crusader,
            distance_squared: distance,
            building: bc.land_building() as i32,
            inner_sphere: b_inner,
        };
        i.record(b"CBRH", &g, &range(&g));
    }
    let a_inner: f32 = af.mInnerCollisionSphere;
    for flags in 0..4 {
        let q = EeCombatReachIn {
            distance_squared: distance,
            radius: a_inner,
            other_radius: b_inner,
            scale: 0.0,
            flag_a: flags & 1,
            flag_b: flags >> 1,
        };
        i.record(b"CBRW", &q, &work_reach(&q));
        i.record(b"CBRT", &q, &gather_reach(&q));
    }
    // The shot is linked through the upgrade, which need not name the same
    // class as the unit itself. Both locations are the complex transforms.
    let shot = read_unit_in(owner, UnitKey::Id(id), |world, _| {
        let (_, projectile) = world.upgrade(s.handle())?.linked_classes(world.unit_classes());
        Some((projectile?.fields.mAcceleration, a.location_in(world), b.location_in(world)))
    });
    if let Some((acceleration, from, to)) = shot {
        let speed: f32 = sf.mLaunchSpeed;
        for high in 0..2 {
            let p = EeCombatBallisticIn {
                from_x: from[0],
                from_y: from[1],
                from_z: from[2],
                to_x: to[0],
                to_y: to[1],
                to_z: to[2],
                speed,
                acceleration,
                high,
            };
            i.record(b"CBBP", &p, &ballistic(&p));
        }
    }
}

/// The sweep (EE-SIM's capture, every five game minutes, under the world).
pub fn ee_sim_driver_combat_sweep(
    owner: &dyn ee_sim::world::game_hooks::GameWorld,
    input: &EeSimDriverCombatSweep<'_>,
    token: &ee_sim::world::WorldRead,
    world: WorldView<'_>,
) {
    if !input.recording.active() {
        return;
    }
    let mut other: Option<u64> = None;
    for p in 1..world.num_players() as usize {
        let Some(player) = world.player(p) else { continue };
        // Preserve list order and release the arena before invoking combat callbacks.
        let mut ids = Vec::new();
        crate::gamecpp::records::visit_player_units_in(owner, &player, |_, unit| {
            if unit.hit_points() > 0 && unit.stats().is_some() {
                ids.extend(unit.complex_unit().and_then(|u| u.unit_id()));
            }
        });
        let all: Vec<_> = ids.into_iter().rev().take(64).rev().filter_map(|id| UnitView::of(token, id)).collect();
        for adjacent in all.windows(2) {
            pair(owner, input, adjacent[0], adjacent[1], other);
        }
        if let Some(last) = all.last() {
            other = Some(last.handle());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_distance() {
        assert_eq!(tag(b"CBTM"), 0x4d54_4243);
        assert_eq!(distance_squared([3.0, 4.0, 9.0], [0.0, 0.0, -2.0]), 25.0);
        let r = EeCombatTimerIn { timer: 1, tick_ms: 2, interval: 3 };
        let result = EeCombatTimerOut { timer: -1, due: 4 };
        assert_eq!(payload(&r, &result), [1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 255, 255, 255, 255, 4, 0, 0, 0]);
        assert_eq!(
            payload(&[-0.0f32, f32::from_bits(0x7fc01234)], &-2),
            [0, 0, 0, 128, 52, 18, 192, 127, 254, 255, 255, 255]
        );
    }
}
