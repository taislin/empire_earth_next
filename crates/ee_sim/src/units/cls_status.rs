//! The status ticks of `EEUnitClass` (the unit classes cluster, round 1; EEUnitClass.cpp until this round):
//! `UpdateCamouflageTimer` (the camouflage timers' events applied, the cloak's fade) and `RegeneratePower`. Their
//! decisions were already ee_units step.rs' (`step_camouflage`, `cloak_fade`, `step_power`, called here as the C++
//! called them); the events' application, the reads and the USTM notes are now here too. The C++ members are
//! one-line calls of the entry points in cls_status_host.rs.
//!
//! The world is the [`StatusHost`]: the unit's records (read and stored in place), the local player's view of a
//! cloaked unit and the mini map, the chained setters (`SetCloakableChain`, `SetCloakedChain`, `SetOpacityChain`),
//! the physics' clock, the rules and the USTM notes (TEST ONLY: only while the capture runs).

// `c_long` casts are needed on LP64. The C++'s negated float comparisons and its clamp's if-chain are kept as
// written (they differ from the flipped comparison and `clamp` for a NaN).
#![allow(clippy::unnecessary_cast, clippy::neg_cmp_op_on_partial_ord, clippy::manual_clamp)]

use crate::units::step::{
    EeUnitsCamoEvent, EeUnitsPowerIn, EeUnitsPowerOut, EE_UNITS_CAMO_CAMOUFLAGED_OFF, EE_UNITS_CAMO_CAMOUFLAGED_ON,
    EE_UNITS_CAMO_CLOAKABLE_OFF, EE_UNITS_CAMO_CLOAKABLE_ON, EE_UNITS_CAMO_CLOAKED_OFF, EE_UNITS_CAMO_CLOAKED_ON,
    EE_UNITS_CAMO_HIDE, EE_UNITS_CAMO_MAX_EVENTS, EE_UNITS_CAMO_SET_SECOND, EE_UNITS_CAMO_SET_TIMER,
    EE_UNITS_CAMO_SHOW,
};
use crate::units::unit_fields::EeUnitsComplexUnitFields;
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;

/// The USTM kinds (ee/EEUnitStore.h `kUnitStep*`) and the capitol's unit type.
/// cbindgen:ignore
mod k {
    pub const STEP_POWER: u32 = 4;
    pub const STEP_CAMOUFLAGE: u32 = 7;
    pub const STEP_CLOAK_FADE: u32 = 8;
    pub const T_CAPITOL: u64 = 0x29;
}
use k::*;

/// A float's bits (the notes' words).
fn bits(f: f32) -> u32 {
    f.to_bits()
}

/// The physics' clock: `mTickTimeMs`, `GetTickTime()`, `mGameTime`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    pub tick_ms: i64,
    pub tick_time: f32,
    pub game_time: i64,
}

/// A unit's metadata read by status ticks.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnitMeta {
    pub id: u32,
    pub hit_points: i32,
    pub unit_type: u64,
    pub is_projectile: bool,
    pub player: u64,
    pub player_id: i32,
    pub concealed: bool,
}

/// Only the scalar fields needed after callbacks. Cloning the whole complex
/// unit would also copy its queues, cargo and effects on each status check.
#[derive(Clone, Copy, Debug, Default)]
pub struct StatusFields {
    timer: u32,
    second: u32,
    cloakable: bool,
    cloaked: bool,
    pulse: bool,
    opacity: f32,
    built: bool,
    power: i32,
    regen_timer: i32,
    roll: f32,
}

impl From<&EeUnitsComplexUnitFields> for StatusFields {
    fn from(cx: &EeUnitsComplexUnitFields) -> Self {
        Self {
            timer: cx.mCamouflageTimer,
            second: cx.mU32C,
            cloakable: cx.mIsCloakable,
            cloaked: cx.mIsCloaked,
            pulse: cx.mCloaked != 0,
            opacity: cx.mOpacity,
            built: cx.mIsBuilt,
            power: cx.mPower,
            regen_timer: cx.mPowerRegenTimer,
            roll: cx.mRoll,
        }
    }
}

/// Read together before consulting the clock or applying any events.
pub struct CamouflageStart {
    pub id: u32,
    pub unit_type: u64,
    pub timer: u32,
    pub second: u32,
    pub no_vital: bool,
}

/// The world the status ticks ask (the game's: cls_status_host.rs).
pub trait StatusHost {
    /// a unit's complex fields snapshot, in-place editor, metadata, stats, and class fields
    fn status(&mut self, obj: u64) -> StatusFields;
    fn edit_cx(&mut self, obj: u64, f: &mut dyn FnMut(&mut EeUnitsComplexUnitFields));
    fn unit_meta(&mut self, obj: u64) -> UnitMeta;
    fn stats(&mut self, unit: u64) -> EeUnitsUnitClassUpgradeFields;
    fn land_building(&mut self, class: u64) -> bool;
    fn class_fields(&mut self, class: u64) -> crate::units::unit_class_fields::EeUnitsUnitClassFields;
    fn camouflage_start(&mut self, unit: u64) -> CamouflageStart;
    fn clock(&mut self) -> Clock;
    /// `gWorld.mInCinematic`, `EEGetRules().mCombat.mPowerRegenerationInterval`
    fn in_cinematic(&mut self) -> bool;
    fn power_interval(&mut self) -> i64;
    /// `EEIsCloakedEnemyOf(unit, gWorld.GetCurrentPlayer())`; the mini map's move of the unit onto (`show`) or off
    /// its tile
    fn cloaked_enemy(&mut self, unit: u64) -> bool;
    fn mini_map_move(&mut self, unit: u64, show: bool);
    /// `SetCloakableChain(on)`, `SetCloakedChain(on)`, `SetOpacityChain(opacity)`
    fn set_cloakable_chain(&mut self, unit: u64, on: bool);
    fn set_cloaked_chain(&mut self, unit: u64, on: bool);
    fn set_opacity_chain(&mut self, unit: u64, opacity: f32);
    /// the class's `UpdateCloakDetection(unit)`
    fn cloak_detection(&mut self, class: u64, unit: u64);
    /// TEST ONLY: whether the capture runs; `EEUnitStepNote(kind, id, words)`
    fn noting(&mut self) -> bool;
    fn note(&mut self, kind: u32, id: u32, words: &[u32]);
    /// ee_units step.rs' `ee_units_step_camouflage` and `ee_units_step_power` (over the unit store)
    /// `HasEffect(8)`: the area effects' cloak radius (`mAffectingAreaEffects.ApplyModifiers(3, 0, out, unit)`)
    fn area_cloak_radius(&mut self, unit: u64) -> Option<i64>;
    /// `gWorldTable.GetFloatValue(kWorldCamouflageTiming)`
    fn camouflage_timing(&mut self) -> f32;
    /// `obj->GetPosition(out)`; `EEGetUnitsNear(point, radius, out)`; the player's `mEnemies[id] != 0`
    fn position(&mut self, obj: u64) -> [f32; 3];
    fn units_near(&mut self, point: [f32; 3], radius: f32) -> Vec<u64>;
    fn enemy(&mut self, player: u64, id: i32) -> bool;
    /// the unit's `GetMaxVelocity()`; `gPhysics->mRandom.Generate()`, `gPhysics->GetRandom(min, max)`
    fn max_velocity(&mut self, unit: u64) -> f32;
    fn random(&mut self) -> f32;
    fn random_range(&mut self, min: f32, max: f32) -> f32;
    #[allow(clippy::too_many_arguments)] // the decision's inputs
    fn step_camouflage(
        &mut self,
        id: u32,
        unit: u64,
        timer: u32,
        second: u32,
        no_vital: bool,
        tick_ms: i64,
    ) -> Vec<EeUnitsCamoEvent>;
    #[allow(clippy::too_many_arguments)] // the decision's inputs
    fn step_power(
        &mut self,
        id: u32,
        unit: u64,
        power: i64,
        timer: i64,
        built: bool,
        land: bool,
        inp: &EeUnitsPowerIn,
    ) -> EeUnitsPowerOut;
}

/// `CamouflageNote`'s 48 words at most.
struct Words(Vec<u32>);

impl Words {
    fn add(&mut self, w: u32) {
        if self.0.len() < 48 {
            self.0.push(w);
        }
    }
}

/// `EEUnitClass::UpdateCamouflageTimer(unit)`: the timers' events (the mini map's move only when the unit is then
/// a cloaked enemy of the local player), then for a cloakable unit the detection and the cloak's fade.
pub fn update_camouflage_timer<H: StatusHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let CamouflageStart { id, unit_type, timer, second, no_vital } = h.camouflage_start(unit);
    let mut note = Words(Vec::new());
    let noting = h.noting() && ((timer & 0x7fff_ffff) > 0 || second > 0);
    let clock = h.clock();
    note.add(timer);
    note.add(second);
    note.add(u32::from(no_vital));
    note.add(clock.tick_ms as u32);
    let events = h.step_camouflage(id, unit, timer, second, no_vital, clock.tick_ms);
    for e in events.iter().take(EE_UNITS_CAMO_MAX_EVENTS) {
        match e.code {
            EE_UNITS_CAMO_SHOW | EE_UNITS_CAMO_HIDE => {
                let moved = h.cloaked_enemy(unit);
                if moved {
                    h.mini_map_move(unit, e.code == EE_UNITS_CAMO_SHOW);
                }
                note.add(e.code | if moved { 0x100 } else { 0 });
            }
            EE_UNITS_CAMO_CLOAKABLE_OFF | EE_UNITS_CAMO_CLOAKABLE_ON => {
                h.set_cloakable_chain(unit, e.code == EE_UNITS_CAMO_CLOAKABLE_ON);
                note.add(e.code);
            }
            EE_UNITS_CAMO_CLOAKED_OFF | EE_UNITS_CAMO_CLOAKED_ON => {
                h.set_cloaked_chain(unit, e.code == EE_UNITS_CAMO_CLOAKED_ON);
                note.add(e.code);
            }
            EE_UNITS_CAMO_CAMOUFLAGED_OFF | EE_UNITS_CAMO_CAMOUFLAGED_ON => {
                // `SetCamouflaged`: the timer's top bit
                h.edit_cx(unit, &mut |cx| {
                    let t = cx.mCamouflageTimer as u32;
                    let t = if e.code == EE_UNITS_CAMO_CAMOUFLAGED_ON { t | 0x8000_0000 } else { t & 0x7fff_ffff };
                    cx.mCamouflageTimer = t as _;
                });
                note.add(e.code);
            }
            EE_UNITS_CAMO_SET_TIMER => {
                h.edit_cx(unit, &mut |cx| cx.mCamouflageTimer = e.value as _);
                note.add(e.code);
                note.add(e.value);
            }
            EE_UNITS_CAMO_SET_SECOND => {
                h.edit_cx(unit, &mut |cx| cx.mU32C = e.value as _);
                note.add(e.code);
                note.add(e.value);
            }
            _ => {}
        }
    }
    if noting {
        let status = h.status(unit);
        note.add(status.timer as u32);
        note.add(status.second as u32);
        h.note(STEP_CAMOUFLAGE, id, &note.0);
    }
    if !h.status(unit).cloakable {
        return;
    }
    h.cloak_detection(class, unit);
    let status = h.status(unit);
    let before = status.opacity;
    let cloaked = status.cloakable && status.cloaked;
    let power = h.stats(unit).mPower;
    let pulse = unit_type == T_CAPITOL && power > 0 && !h.cloaked_enemy(unit) && status.pulse;
    let clock = h.clock();
    let opacity = crate::units::step::ee_units_step_cloak_fade(
        before,
        u8::from(cloaked),
        clock.tick_time,
        u8::from(pulse),
        clock.game_time,
    );
    if h.noting() {
        let words = [
            bits(before),
            u32::from(cloaked),
            bits(clock.tick_time),
            u32::from(pulse),
            clock.game_time as u32,
            bits(opacity),
        ];
        h.note(STEP_CLOAK_FADE, id, &words);
    }
    h.set_opacity_chain(unit, opacity);
}

/// `EEUnitClass::RegeneratePower(unit)`: the regeneration over the unit store (step.rs `step_power`), its writes
/// through the C++'s setters' stores.
pub fn regenerate_power<H: StatusHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let meta = h.unit_meta(unit);
    let s = h.stats(unit);
    let in_cinematic = h.in_cinematic();
    let land = h.land_building(class);
    let clock = h.clock();
    let interval = h.power_interval();
    let status = h.status(unit);
    let mut words = [
        s.mPowerRegeneration as u32,
        s.mPower as u32,
        u32::from(in_cinematic),
        u32::from(land),
        u32::from(status.built),
        status.power as u32,
        status.regen_timer as u32,
        clock.tick_ms as u32,
        interval as u32,
        0,
        0,
        0,
        0,
    ];
    let inp = EeUnitsPowerIn {
        regeneration: s.mPowerRegeneration as i64,
        max_power: s.mPower as i64,
        in_cinematic: u8::from(in_cinematic),
        interval,
        tick_ms: clock.tick_ms,
    };
    let out = h.step_power(meta.id, unit, status.power as i64, status.regen_timer as i64, status.built, land, &inp);
    if out.write != 0 {
        h.edit_cx(unit, &mut |cx| {
            if out.set_power != 0 && cx.mPower as i64 != out.power {
                cx.mPower = out.power as _;
            }
            if cx.mPowerRegenTimer as i64 != out.regen_timer {
                cx.mPowerRegenTimer = out.regen_timer as _;
            }
        });
    }
    if h.noting() {
        let status = h.status(unit);
        words[9] = u32::from(out.write);
        words[10] = u32::from(out.set_power);
        words[11] = if words[10] != 0 { status.power as u32 } else { 0 };
        words[12] = if words[9] != 0 { status.regen_timer as u32 } else { 0 };
        h.note(STEP_POWER, meta.id, &words);
    }
}

/// `EEUnitClass::UpdateCloakDetection(unit)`: a living cloaked unit is uncloaked while an enemy is within its cloak
/// radius (an area effect's, the camouflage's share of its range, else its class's); the mini map moves it when the
/// local player's view of it changes.
pub fn update_cloak_detection<H: StatusHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    let meta = h.unit_meta(unit);
    let player = meta.player;
    let old_concealed = meta.concealed;
    let mut concealed = true;
    if !(meta.hit_points > 0) {
        return;
    }
    let position = h.position(unit);
    let old_visible = h.cloaked_enemy(unit);
    h.set_cloaked_chain(unit, true);
    let cloak_radius = h.class_fields(class).mCloakRadius as i64;
    let radius = if let Some(r) = h.area_cloak_radius(unit) {
        r.max(cloak_radius)
    } else if h.status(unit).second != 0 {
        let timing = h.camouflage_timing();
        i64::from(ee_base::math::um::lrintf(timing * h.stats(unit).mRange))
    } else {
        cloak_radius
    };
    if radius as f32 > 0.0 {
        for other in h.units_near(position, radius as f32 + 0.5) {
            let o = h.unit_meta(other);
            if other == unit
                || !(o.hit_points > 0)
                || o.player_id == 0
                || o.is_projectile
                || o.player == player
                || !h.enemy(player, o.player_id)
            {
                continue;
            }
            h.set_cloaked_chain(unit, false);
            concealed = false;
            break;
        }
    }
    let visible = h.cloaked_enemy(unit);
    if old_concealed == concealed {
        return;
    }
    if old_concealed && old_visible && !visible {
        h.mini_map_move(unit, true);
    } else if concealed && !old_visible && visible {
        h.mini_map_move(unit, false);
    }
}

/// `EEUnitClass::UnitDamaged(unit, attacker, damage)`: a moving, living space unit rocks by a random roll to
/// either side, clamped to the maximum roll.
pub fn unit_damaged<H: StatusHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    const MIN_ROLL: f32 = 0.05;
    const MAX_ROLL: f32 = 0.2;
    let domains = h.class_fields(class).mDomains;
    if domains & 8 == 0 || unit == 0 || !(h.max_velocity(unit) > 0.0) {
        return;
    }
    if !(h.unit_meta(unit).hit_points > 0) {
        return;
    }
    let delta =
        if h.random() < 0.5 { h.random_range(MIN_ROLL, MAX_ROLL) } else { h.random_range(-MAX_ROLL, -MIN_ROLL) };
    let mut value = h.status(unit).roll;
    value += delta;
    if value > MAX_ROLL {
        value = MAX_ROLL;
    } else if value < -MAX_ROLL {
        value = -MAX_ROLL;
    }
    h.edit_cx(unit, &mut |cx| cx.mRoll = value);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::unit_class_fields::EeUnitsUnitClassFields;
    use crate::units::unit_fields::{EeUnitsRtsUnitFields, EeUnitsUnitFields};

    #[derive(Default)]
    struct Mock {
        rts: Box<EeUnitsRtsUnitFields>,
        unit: Box<EeUnitsUnitFields>,
        cx: Box<EeUnitsComplexUnitFields>,
        class: Box<EeUnitsUnitClassFields>,
        stats: Box<EeUnitsUnitClassUpgradeFields>,
        events: Vec<EeUnitsCamoEvent>,
        detection: Option<(bool, f32)>,
        power: EeUnitsPowerOut,
        enemy: bool,
        near: Vec<u64>,
        log: Vec<String>,
        notes: Vec<(u32, Vec<u32>)>,
    }

    impl StatusHost for Mock {
        fn status(&mut self, _obj: u64) -> StatusFields {
            StatusFields::from(&*self.cx)
        }
        fn edit_cx(&mut self, _obj: u64, f: &mut dyn FnMut(&mut EeUnitsComplexUnitFields)) {
            f(&mut self.cx);
        }
        fn unit_meta(&mut self, _obj: u64) -> UnitMeta {
            UnitMeta {
                id: self.rts.mUnitID as u32,
                hit_points: self.unit.mHitPoints,
                unit_type: self.class.mUnitType as u64,
                is_projectile: self.class.mIsProjectile,
                player: 0,
                player_id: 0,
                concealed: self.cx.mIsCloakable && self.cx.mIsCloaked,
            }
        }
        fn stats(&mut self, _unit: u64) -> EeUnitsUnitClassUpgradeFields {
            *self.stats
        }
        fn land_building(&mut self, _class: u64) -> bool {
            true
        }
        fn class_fields(&mut self, _class: u64) -> EeUnitsUnitClassFields {
            *self.class
        }
        fn area_cloak_radius(&mut self, _unit: u64) -> Option<i64> {
            None
        }
        fn camouflage_timing(&mut self) -> f32 {
            0.5
        }
        fn position(&mut self, _obj: u64) -> [f32; 3] {
            [1.0, 1.0, 0.0]
        }
        fn units_near(&mut self, _point: [f32; 3], radius: f32) -> Vec<u64> {
            self.log.push(format!("near {radius}"));
            self.near.clone()
        }
        fn enemy(&mut self, _player: u64, _id: i32) -> bool {
            true
        }
        fn max_velocity(&mut self, _unit: u64) -> f32 {
            1.0
        }
        fn random(&mut self) -> f32 {
            0.25
        }
        fn random_range(&mut self, min: f32, max: f32) -> f32 {
            (min + max) * 0.5
        }
        fn camouflage_start(&mut self, _unit: u64) -> CamouflageStart {
            CamouflageStart {
                id: self.rts.mUnitID,
                unit_type: self.class.mUnitType as u64,
                timer: self.cx.mCamouflageTimer,
                second: self.cx.mU32C,
                no_vital: false,
            }
        }
        fn clock(&mut self) -> Clock {
            Clock { tick_ms: 125, tick_time: 0.125, game_time: 9000 }
        }
        fn in_cinematic(&mut self) -> bool {
            false
        }
        fn power_interval(&mut self) -> i64 {
            5000
        }
        fn cloaked_enemy(&mut self, _unit: u64) -> bool {
            self.enemy
        }
        fn mini_map_move(&mut self, _unit: u64, show: bool) {
            self.log.push(format!("mini map {show}"));
        }
        fn set_cloakable_chain(&mut self, _unit: u64, on: bool) {
            self.cx.mIsCloakable = on;
            self.log.push(format!("cloakable {on}"));
        }
        fn set_cloaked_chain(&mut self, _unit: u64, on: bool) {
            self.log.push(format!("cloaked {on}"));
        }
        fn set_opacity_chain(&mut self, _unit: u64, opacity: f32) {
            self.log.push(format!("opacity {opacity}"));
        }
        fn cloak_detection(&mut self, _class: u64, _unit: u64) {
            self.log.push("detection".into());
            if let Some((cloaked, opacity)) = self.detection {
                self.cx.mIsCloaked = cloaked;
                self.cx.mOpacity = opacity;
            }
        }
        fn noting(&mut self) -> bool {
            true
        }
        fn note(&mut self, kind: u32, _id: u32, words: &[u32]) {
            self.notes.push((kind, words.to_vec()));
        }
        fn step_camouflage(
            &mut self,
            _id: u32,
            _unit: u64,
            _t: u32,
            _s: u32,
            _v: bool,
            _ms: i64,
        ) -> Vec<EeUnitsCamoEvent> {
            self.events.clone()
        }
        fn step_power(
            &mut self,
            _id: u32,
            _u: u64,
            _p: i64,
            _t: i64,
            _b: bool,
            _l: bool,
            _i: &EeUnitsPowerIn,
        ) -> EeUnitsPowerOut {
            self.power
        }
    }

    #[test]
    fn camouflage_events_are_applied_in_order() {
        let mut m = Mock::default();
        m.cx.mCamouflageTimer = 7;
        m.enemy = true;
        m.events = vec![
            EeUnitsCamoEvent { code: EE_UNITS_CAMO_SET_TIMER, value: 3 },
            EeUnitsCamoEvent { code: EE_UNITS_CAMO_CAMOUFLAGED_ON, value: 0 },
            EeUnitsCamoEvent { code: EE_UNITS_CAMO_HIDE, value: 0 },
            EeUnitsCamoEvent { code: EE_UNITS_CAMO_CLOAKABLE_ON, value: 0 },
        ];
        update_camouflage_timer(&mut m, 0, 1);
        assert_eq!(m.cx.mCamouflageTimer as u32, 0x8000_0003);
        assert_eq!(m.log[..3], ["mini map false", "cloakable true", "detection"]);
        assert!(m.log[3].starts_with("opacity "));
        assert_eq!(m.notes[0].0, STEP_CAMOUFLAGE);
        assert_eq!(m.notes[0].1, [7, 0, 0, 125, 9, 3, 8, 0x102, 4, 0x8000_0003, 0]);
        assert_eq!(m.notes[1].0, STEP_CLOAK_FADE);
    }

    #[test]
    fn fade_uses_the_status_after_detection() {
        let mut m = Mock::default();
        m.cx.mIsCloakable = true;
        m.cx.mOpacity = 1.0;
        m.detection = Some((true, 0.375));
        update_camouflage_timer(&mut m, 0, 1);
        assert_eq!(m.notes.len(), 1);
        assert_eq!(m.notes[0].0, STEP_CLOAK_FADE);
        assert_eq!(&m.notes[0].1[..2], &[0.375_f32.to_bits(), 1]);
    }

    #[test]
    fn not_cloakable_stops_after_the_timers() {
        let mut m = Mock::default();
        update_camouflage_timer(&mut m, 0, 1);
        assert!(m.log.is_empty());
        assert!(m.notes.is_empty());
    }

    #[test]
    fn power_writes_and_notes() {
        let mut m = Mock::default();
        m.stats.mPowerRegeneration = 2;
        m.stats.mPower = 10;
        m.cx.mPower = 4;
        m.cx.mPowerRegenTimer = 100;
        m.cx.mIsBuilt = true;
        m.power = EeUnitsPowerOut { write: 1, set_power: 1, power: 6, regen_timer: 5000 };
        regenerate_power(&mut m, 0, 1);
        assert_eq!(m.cx.mPower, 6);
        assert_eq!(m.cx.mPowerRegenTimer, 5000);
        assert_eq!(m.notes[0], (STEP_POWER, vec![2, 10, 0, 1, 1, 4, 100, 125, 5000, 1, 1, 6, 5000]));
    }

    #[test]
    fn an_enemy_near_uncloaks() {
        let mut m = Mock::default();
        m.unit.mHitPoints = 5;
        m.class.mCloakRadius = 3;
        m.cx.mIsCloakable = true;
        m.cx.mIsCloaked = true;
        // the other unit is the mock's same records: a living enemy (player id 0 in the mock: skipped)
        m.near = vec![1, 2];
        update_cloak_detection(&mut m, 0, 1);
        assert_eq!(m.log, ["cloaked true", "near 3.5"]);
        m.class.mCloakRadius = 0;
        m.log.clear();
        update_cloak_detection(&mut m, 0, 1);
        assert_eq!(m.log, ["cloaked true"]);
    }

    #[test]
    fn a_space_unit_rocks() {
        let mut m = Mock::default();
        m.unit.mHitPoints = 1;
        m.class.mDomains = 8;
        m.cx.mRoll = 0.1;
        unit_damaged(&mut m, 0, 1);
        assert_eq!(m.cx.mRoll, 0.2);
        m.class.mDomains = 2;
        m.cx.mRoll = 0.0;
        unit_damaged(&mut m, 0, 1);
        assert_eq!(m.cx.mRoll, 0.0);
    }
}
