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

use crate::units::step::{self, CamouflageEvent, EeUnitsPowerIn, UnitStep};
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
    pub cinematic: bool,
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
    pub capture: Option<std::sync::Arc<crate::app::capture::Recording>>,
    pub id: u32,
    pub unit_type: u64,
    pub timer: u32,
    pub second: u32,
    pub no_vital: bool,
    pub tick_ms: i64,
    pub events: Vec<CamouflageEvent>,
}

/// The world the status ticks ask (the game's: cls_status_host.rs).
pub trait StatusHost {
    /// a unit's complex fields snapshot, in-place editor, metadata, stats, and class fields
    fn status(&mut self, obj: u64) -> StatusFields;
    fn edit_cx(&mut self, obj: u64, f: &mut dyn FnMut(&mut EeUnitsComplexUnitFields));
    fn unit_meta(&mut self, obj: u64) -> UnitMeta;
    fn stats(&mut self, unit: u64) -> EeUnitsUnitClassUpgradeFields;
    fn class_fields(&mut self, class: u64) -> crate::units::unit_class_fields::EeUnitsUnitClassFields;
    fn camouflage_start(&mut self, unit: u64) -> CamouflageStart;
    /// Snapshot the unit again after cloak detection has run its callbacks.
    fn fade_state(&mut self, unit: u64, capitol: bool) -> (StatusFields, bool, Clock);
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
    fn note(&mut self, recording: &crate::app::capture::Recording, kind: u32, id: u32, words: &[u32]) {
        recording.unit_notes().step(kind, id, words);
    }
    /// ee_units step.rs' `ee_units_step_camouflage` and `ee_units_step_power` (over the unit store)
    /// `HasEffect(8)`: the area effects' cloak radius (`mAffectingAreaEffects.ApplyModifiers(3, 0, out, unit)`)
    fn area_cloak_radius(&mut self, unit: u64) -> Option<i64>;
    /// `gWorldTable.GetFloatValue(kWorldCamouflageTiming)`
    fn camouflage_timing(&mut self) -> f32;
    /// `obj->GetPosition(out)`; `EEGetUnitsNear(point, radius, out)`; the player's `mEnemies[id] != 0`
    fn position(&mut self, obj: u64) -> [f32; 3];
    fn units_near(&mut self, point: [f32; 3], radius: f32) -> Vec<u64>;
    fn enemy(&mut self, player: u64, id: i32) -> bool;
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
    let CamouflageStart { capture, id, unit_type, timer, second, no_vital, tick_ms, events } = h.camouflage_start(unit);
    let mut note = Words(Vec::new());
    let noting = capture.as_deref().filter(|_| (timer & 0x7fff_ffff) > 0 || second > 0);
    note.add(timer);
    note.add(second);
    note.add(u32::from(no_vital));
    note.add(tick_ms as u32);
    for event in events.into_iter().take(16) {
        let (mut code, value) = event.note_words();
        match event {
            CamouflageEvent::MapVisible(show) => {
                if h.cloaked_enemy(unit) {
                    h.mini_map_move(unit, show);
                    code |= 0x100;
                }
            }
            CamouflageEvent::Cloakable(on) => h.set_cloakable_chain(unit, on),
            CamouflageEvent::Cloaked(on) => h.set_cloaked_chain(unit, on),
            CamouflageEvent::Camouflaged(on) => {
                h.edit_cx(unit, &mut |cx| {
                    let timer = cx.mCamouflageTimer as u32;
                    cx.mCamouflageTimer = if on { timer | 0x8000_0000 } else { timer & 0x7fff_ffff } as _;
                });
            }
            CamouflageEvent::Timer(t) => h.edit_cx(unit, &mut |cx| cx.mCamouflageTimer = t as _),
            CamouflageEvent::SecondTimer(t) => h.edit_cx(unit, &mut |cx| cx.mU32C = t as _),
        }
        note.add(code);
        if let Some(v) = value {
            note.add(v);
        }
    }
    if let Some(recording) = noting {
        let status = h.status(unit);
        note.add(status.timer as u32);
        note.add(status.second as u32);
        h.note(recording, STEP_CAMOUFLAGE, id, &note.0);
    }
    if !h.status(unit).cloakable {
        return;
    }
    h.cloak_detection(class, unit);
    let (status, visible_capitol, clock) = h.fade_state(unit, unit_type == T_CAPITOL);
    let before = status.opacity;
    let cloaked = status.cloakable && status.cloaked;
    let pulse = visible_capitol && status.pulse;
    let opacity = crate::units::step::cloak_fade(before, cloaked, clock.tick_time, pulse, clock.game_time);
    if let Some(recording) = capture.as_deref() {
        let words = [
            bits(before),
            u32::from(cloaked),
            bits(clock.tick_time),
            u32::from(pulse),
            clock.game_time as u32,
            bits(opacity),
        ];
        h.note(recording, STEP_CLOAK_FADE, id, &words);
    }
    h.set_opacity_chain(unit, opacity);
}

impl UnitStep<'_> {
    /// The store may override the unit members. Apply its result to the
    /// original arena generation, then capture the actual post-write values.
    pub(super) fn power(self, class: u64, clock: Clock, interval: i64) {
        let UnitStep { world, handle, key, id, capture } = self;
        let unit = key.and_then(|key| world.units().get(key));
        let s = unit
            .and_then(|u| world.upgrade(crate::ids::StatsHandle::opt_u64(u.unit.mStats)))
            .map(|s| s.fields)
            .unwrap_or_default();
        let land = world
            .unit_classes()
            .by_handle(class)
            .is_some_and(|c| crate::units::cls_dispatch::is_land_building(c.fields.mCategory as usize));
        let in_cinematic = clock.cinematic;
        let status = unit.map(|u| StatusFields::from(&u.complex)).unwrap_or_default();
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
        let member = crate::units::store::EeUnitRecord {
            power: i64::from(status.power),
            power_regen_timer: i64::from(status.regen_timer),
            built: u8::from(status.built),
            land_building: u8::from(land),
            ..Default::default()
        };
        let out =
            world.with_unit_store_ctx(|s, d| step::step_power(s, &mut d.unit_notes().reads, id, handle, &member, &inp));
        if out.write != 0 {
            if let Some(u) = key.and_then(|key| world.units_mut().get_mut(key)) {
                let cx = &mut u.complex;
                if out.set_power != 0 && i64::from(cx.mPower) != out.power {
                    cx.mPower = out.power as i32;
                }
                if i64::from(cx.mPowerRegenTimer) != out.regen_timer {
                    cx.mPowerRegenTimer = out.regen_timer as i32;
                }
            }
        }
        if capture {
            let after = key.and_then(|key| world.units().get(key));
            words[9] = u32::from(out.write);
            words[10] = u32::from(out.set_power);
            if let Some(u) = after {
                if out.set_power != 0 {
                    words[11] = u.complex.mPower as u32;
                }
                if out.write != 0 {
                    words[12] = u.complex.mPowerRegenTimer as u32;
                }
            }
            world.shared.recording.unit_notes().step(STEP_POWER, id, &words);
        }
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

/// Snapshot the victim's class and its complex unit together. The RNG and
/// the resulting roll update must run after releasing the world.
pub struct DamageRoll {
    unit: u64,
    random: std::sync::Arc<ee_base::random::RandomStream>,
}

impl DamageRoll {
    pub fn prepare(world: &crate::World, victim: &crate::world::Unit) -> Option<Self> {
        if world.class(victim.unit.mUnitClass?)?.fields.mDomains & 8 == 0 {
            return None;
        }
        let unit = world.units().get(victim.unit.mComplexUnit?)?;
        (unit.unit.mHitPoints > 0 && crate::units::pm_flight::rates_in(world, unit).linear.max > 0.)
            .then(|| Self { unit: unit.as_handle(), random: world.shared.random.clone() })
    }

    /// `EEUnitClass::UnitDamaged` rocks a moving, living space unit to either side.
    pub(super) fn apply_to<H: StatusHost + ?Sized>(self, h: &mut H) {
        const MIN_ROLL: f32 = 0.05;
        const MAX_ROLL: f32 = 0.2;
        let unit = self.unit;
        let (min, max) = if self.random.generate() < 0.5 { (MIN_ROLL, MAX_ROLL) } else { (-MAX_ROLL, -MIN_ROLL) };
        let delta = self.random.generate() * (max - min) + min;
        let mut value = h.status(unit).roll;
        value += delta;
        if value > MAX_ROLL {
            value = MAX_ROLL;
        } else if value < -MAX_ROLL {
            value = -MAX_ROLL;
        }
        h.edit_cx(unit, &mut |cx| cx.mRoll = value);
    }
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
        events: Vec<CamouflageEvent>,
        detection: Option<(bool, f32)>,
        enemy: bool,
        near: Vec<u64>,
        log: Vec<String>,
        notes: Vec<(u32, Vec<u32>)>,
    }

    const TEST_CLOCK: Clock = Clock { tick_ms: 125, tick_time: 0.125, game_time: 9000, cinematic: false };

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
        fn camouflage_start(&mut self, _unit: u64) -> CamouflageStart {
            CamouflageStart {
                capture: Some(Default::default()),
                id: self.rts.mUnitID,
                unit_type: self.class.mUnitType as u64,
                timer: self.cx.mCamouflageTimer,
                second: self.cx.mU32C,
                no_vital: false,
                tick_ms: TEST_CLOCK.tick_ms,
                events: self.events.clone(),
            }
        }
        fn fade_state(&mut self, unit: u64, capitol: bool) -> (StatusFields, bool, Clock) {
            (self.status(unit), capitol && self.stats.mPower > 0 && !self.cloaked_enemy(unit), TEST_CLOCK)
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
        fn note(&mut self, _: &crate::app::capture::Recording, kind: u32, _id: u32, words: &[u32]) {
            self.notes.push((kind, words.to_vec()));
        }
    }

    #[test]
    fn camouflage_events_are_applied_in_order() {
        let mut m = Mock::default();
        m.cx.mCamouflageTimer = 7;
        m.enemy = true;
        m.events = vec![
            CamouflageEvent::Timer(3),
            CamouflageEvent::Camouflaged(true),
            CamouflageEvent::MapVisible(false),
            CamouflageEvent::Cloakable(true),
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
        let mut world = crate::World::new();
        let mut class = crate::world::UnitClass::new();
        class.fields.mCategory = 2;
        let class = world.unit_classes_mut().insert(crate::ids::ClassId::new(5), class);
        let mut stats = crate::world::unit_class_upgrade::UnitClassUpgrade::new(None);
        stats.fields.mPowerRegeneration = 2;
        stats.fields.mPower = 10;
        let stats = world.register_upgrade(stats);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.rts.mUnitID = 13;
        unit.unit.mStats = crate::ids::StatsHandle::from_u64(stats);
        unit.complex.mPower = 4;
        unit.complex.mPowerRegenTimer = 100;
        unit.complex.mIsBuilt = true;
        let (id, handle) = world.units_mut().insert(unit, false);
        let mut expected = crate::units::notes::Notes::default();
        UnitStep::new(&mut world, handle, true).power(class, Clock { tick_ms: 125, ..Default::default() }, 5000);
        let unit = world.units().get(id).unwrap();
        assert_eq!(unit.complex.mPower, 6);
        assert_eq!(unit.complex.mPowerRegenTimer, 5000);
        assert_eq!(world.shared.recording.unit_notes().reads.unrecorded, 1);
        expected.step(STEP_POWER, 13, &[2, 10, 0, 1, 1, 4, 100, 125, 5000, 1, 1, 6, 5000]);
        assert_eq!(world.shared.recording.unit_notes().commit(2), expected.commit(2));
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
        let mut world = crate::World::new();
        let id = crate::ids::ClassId::new(2);
        let mut class = crate::world::UnitClass::new();
        class.fields.mDomains = 8;
        world.unit_classes_mut().insert(id, class);
        let mut stats = crate::world::UnitClassUpgrade::new(None);
        stats.fields.mMaxVelocity = 1.;
        let mut moving = Box::new(crate::world::Unit::new(true));
        moving.unit.mStats = crate::ids::StatsHandle::from_u64(world.register_upgrade(stats));
        moving.unit.mHitPoints = 1;
        let (complex, _) = world.units_mut().insert(moving, false);
        let mut victim = crate::world::Unit::new(false);
        victim.unit.mUnitClass = Some(id);
        victim.unit.mComplexUnit = Some(complex);
        m.cx.mRoll = 0.1;
        world.shared.random.set_seed(1);
        let roll = DamageRoll::prepare(&world, &victim).unwrap();
        assert_eq!(world.shared.random.seed(), 1);
        roll.apply_to(&mut m);
        assert_eq!(world.shared.random.seed(), 1_210_316_419);
        assert_eq!(m.cx.mRoll, 0.2);
        world.class_mut(id).unwrap().fields.mDomains = 2;
        m.cx.mRoll = 0.0;
        assert!(DamageRoll::prepare(&world, &victim).is_none());
        world.class_mut(id).unwrap().fields.mDomains = 8;
        world.units_mut().get_mut(complex).unwrap().unit.mHitPoints = 0;
        assert!(DamageRoll::prepare(&world, &victim).is_none());
        assert_eq!(m.cx.mRoll, 0.0);
    }
}
