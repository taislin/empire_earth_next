//! Citizen research, priest conversion decisions, and unit step timers.
//! The live simulation reads owned records and releases borrows before
//! queuing effects or commands. Formula captures include the inputs used.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::combat::captured::FormulaTrace;
use crate::combat::decide::{can_convert as decide_can_convert, EeCombatCanConvertIn, EeCombatCanConvertOut};
use crate::combat::EeCombatConversionIn;
use crate::units::uc_body::*;
use crate::units::uc_create::*;

const GOAL_ATTACK_UNIT: i64 = 2;
const GOAL_LOAD_TRANSPORT: i64 = 7;
const GOAL_EXPLORE: i64 = 10;
const ACTION_IDLE: u32 = 5000;
const ACTION_REPAIR_BUILDING: u32 = 4002;
const ACTION_GATHER_RESOURCE: u32 = 4004;
const TECH_NONE: i64 = 100000;
const CATEGORY_BUILDING_PRIEST: i64 = 0x1e;
#[cfg(not(test))]
const CATEGORY_LAND_PRIEST: i64 = 0xd;
const UNIT_TYPE_TOWN_CENTER: i64 = 0x23;
#[cfg(not(test))]
const UNIT_TYPE_SETTLEMENT: i64 = 0x2b;
#[cfg(not(test))]
const TECH_EPOCH_COPPER: i64 = 2;
/// the temple's swirl and smoke effects (`kGraphicEffectPriestTowerSwirlEffect`, `...SmokeGenerator`)
const PRIEST_TOWER_EFFECTS: [u32; 2] = [0xd9, 0xda];
/// the step notes' kinds (`kUnitStep*`, ee/EEUnitStore.h)
const STEP_KIND_RELOAD: u32 = 1;
const STEP_KIND_TARGET_SEARCH: u32 = 2;
const STEP_KIND_HEAL_SEARCH: u32 = 3;
const STEP_KIND_ROTTING: u32 = 5;
const STEP_KIND_RESOURCES_ROTTING: u32 = 6;
/// The caller holds the unit and its goals in the same read. A stale goal
/// has kind zero, so the caller stops the unit as it would for a null goal.
pub(super) fn queued_kind(world: &crate::World, unit: &crate::world::Unit, index: usize) -> u8 {
    let Some(&goal) = unit.owned_goal_queue(0).and_then(|q| q.goals.get(index)) else {
        return 0;
    };
    crate::units::goal_obj::goal_kind_at_in(world, goal as usize)
}

impl crate::units::step::UnitStep<'_> {
    // Only the preparation is atomic. Research may kill the unit, so its
    // later health check must resolve the record again after the callbacks.
    fn prepare_research(self) -> Option<bool> {
        let u = self.world.units().get(self.key?)?;
        if u.unit.mHitPoints <= 0 {
            return None;
        }
        let stop = u
            .owned_goal_queue(0)
            .is_some_and(|q| (0..q.goals.len()).rev().any(|index| idle_for_goal(queued_kind(self.world, u, index))));
        UnitEdit::ClearResourceAmount.apply_in(self.world, self.handle)?;
        Some(stop)
    }
}

use crate::world::effects::Provider;
use crate::world::graphic_effects::GraphicEffects;
use std::sync::Arc;

#[derive(Default)]
struct EffectSource {
    catalog: Arc<GraphicEffects>,
    provider: Provider,
}

impl EffectSource {
    fn from_session(session: &crate::world::game_hooks::SharedWorld) -> Self {
        Self { catalog: session.graphic_effects.clone(), provider: session.effects }
    }
}

struct RemovalMedia {
    sound: crate::units::audio::Cue,
    media: ee_data::generated::rules_gen::EpochMedia,
    effects: EffectSource,
}

trait CitizenHost: UcHost {
    fn prepare_research(&mut self, unit: u64) -> Option<bool>;
    fn research(&mut self, unit: u64, technology: i64);
    fn removal_media(&mut self, unit: u64) -> RemovalMedia;
    fn thunder_sound(&self, unit: u64, every: u32) -> Option<crate::units::audio::Cue>;
    fn place_effect(&mut self, effects: &EffectSource, id: u32, at: [f32; 3]);
    fn sound_at(&self, at: [f32; 3]) -> [f32; 3];
    fn play_sound(&mut self, sound: crate::units::audio::Cue, params: [f32; 3]) {
        sound.one_shot(params);
    }
    fn advance_work(&mut self, unit: u64) -> Option<i32>;
    fn work_timer(&self, unit: u64) -> i32;
    fn work(&mut self, goal: u64, unit: u64);
    fn fanaticism(&mut self, unit: u64);
    fn research_step(&self, unit: u64) -> Option<(i32, i32, bool)>;
    fn due_research(&mut self, unit: u64) -> Option<(i64, bool)>;
}

fn idle_for_goal(kind: u8) -> bool {
    let kind = i64::from(kind);
    kind == 0 || (kind > GOAL_ATTACK_UNIT && kind != GOAL_LOAD_TRANSPORT && kind != GOAL_EXPLORE)
}

fn thunder_due(id: u32, every: u32) -> bool {
    every != 0 && id.is_multiple_of(every)
}

/// `EEPlayUnitEffect(unit, technology)`: the technology researched on the unit (idling it unless only attack, load
/// or explore goals are queued); if that kills it, the epoch's removal effects and thunder where it stood.
fn play_unit_effect<H: CitizenHost + ?Sized>(h: &mut H, _class: u64, unit: u64, technology: i64) {
    let Some(stop) = h.prepare_research(unit) else { return };
    if stop {
        h.start_unit_action(unit, ACTION_IDLE);
        h.unit_action_changed(unit);
    }
    h.stop_unit_effect(unit);
    h.edit_unit(unit, UnitEdit::ProductionTime(0));
    h.research(unit, technology);
    if h.living(unit) {
        return;
    }
    let position = h.world_position(unit);
    let RemovalMedia { sound, media, effects } = h.removal_media(unit);
    for effect in media.removal_effects {
        h.place_effect(&effects, effect as u32, position);
    }
    if sound.handle == 0 {
        return;
    }
    let mut params = h.sound_at(position);
    if media.removal_pitch_offset != 0.0 {
        let pitch = params[2] + media.removal_pitch_offset;
        params[2] = if -1.0 < pitch { pitch } else { -1.0 };
    }
    h.play_sound(sound, params);
    let every = media.removal_thunder_every as u32;
    if every == 0 {
        return;
    }
    let Some(thunder) = h.thunder_sound(unit, every) else { return };
    if thunder.handle != 0 {
        let params = h.sound_at(position);
        h.play_sound(thunder, params);
    }
}

/// A positive countdown is clamped in storage. Its signed remainder must be
/// carried past the goal callback, which can install the next work interval.
fn advance_work_timer(timer: i32, tick: i32, store: impl FnOnce(i32)) -> Option<i32> {
    match timer.cmp(&0) {
        std::cmp::Ordering::Less => None,
        std::cmp::Ordering::Equal => Some(0),
        std::cmp::Ordering::Greater => {
            let step = timer.wrapping_sub(if tick == 0 { 1 } else { tick });
            store(step.max(0));
            (step <= 0).then_some(step)
        }
    }
}

/// `UpdateCitizen(unit)`: the work timer (the gather or repair goal worked when it runs out), then a due unit
/// research finished (at once under instant build); a Bundeswehr technology goes through `EEPlayUnitEffect`.
fn update_citizen<H: CitizenHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    if let Some(step) = h.advance_work(unit) {
        let action = h.unit_command(unit);
        if action == ACTION_REPAIR_BUILDING || action == ACTION_GATHER_RESOURCE {
            let goal = h.current_goal(unit);
            if goal != 0 {
                h.work(goal, unit);
            }
            // Goal work may have restarted the timer.
            let work = h.work_timer(unit);
            if work > 0 {
                let value = if work > step.wrapping_neg() { work.wrapping_add(step) } else { 1 };
                h.edit_unit(unit, UnitEdit::WorkTimer(value));
            }
        }
    }
    h.fanaticism(unit);
    let Some((production_time, mut frame, instant)) = h.research_step(unit) else { return };
    if frame == 0 {
        frame = 1;
    }
    let left = production_time.wrapping_sub(frame);
    // under instant build a due research finishes at once (the original's goto)
    if !instant && left > 0 {
        return;
    }
    h.edit_unit(unit, UnitEdit::ProductionTime(0));
    if let Some((technology, bundeswehr)) = h.due_research(unit) {
        if bundeswehr {
            play_unit_effect(h, class, unit, technology);
        }
        h.stop_unit_effect(unit);
        h.edit_unit(unit, UnitEdit::ProductionTime(0));
        if !bundeswehr {
            h.research(unit, technology);
        }
    }
}

/// `BasicPriestUpdateConversion(unit)`: a conversion worked with enough faith (stopped at an ally or own unit; the
/// effects shown and the owner warned; after the minimum time a try a second, converting on success).
fn update_conversion<H: ConversionHost + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    convert: impl FnMut(&mut H, u64) -> u64,
) {
    if h.power(unit) < h.cost(unit) {
        return;
    }
    let Some((target, state)) = h.enemy_target(unit) else {
        h.release(unit);
        h.clear_goals(unit);
        hide_conversion(h, class, unit);
        if h.current_goal(unit) == 0 {
            h.start_unit_action(unit, ACTION_IDLE);
        }
        h.class_action_changed(class, unit);
        return;
    };
    if state.indicator == u32::MAX {
        let effect = crate::game_ids::EEGraphicEffectID::kGraphicEffectPriestConversionIndiator as u32;
        let mut handle = 0;
        if h.create_effect(&state.effects, target, effect, &mut handle)
            && h.conversion_effects(unit).indicator != handle
        {
            h.edit_unit(unit, UnitEdit::ConversionEffect(handle));
        }
        show_conversion(h, class, unit);
        h.warn(unit, target);
    }
    let Some(step) = h.conversion_step(unit, class, target) else { return };
    let o = step.trace.conversion(&step.input);
    let time = o.timer;
    if o.due != 0 {
        if step.random.generate() <= o.threshold && h.available(target) {
            convert_target(h, class, unit, target, convert);
        } else {
            h.edit_unit(unit, UnitEdit::WorkTimer(o.miss_timer as i32));
        }
    } else {
        h.edit_unit(unit, UnitEdit::WorkTimer(time as i32));
    }
}

/// `BasicPriestConvertTarget(unit, target)`: the target converted to the priest's player (with area conversion,
/// every convertible seen unit nearby too), the faith spent, the creation sound for the two players involved.
fn convert_target<H: ConversionHost + ?Sized>(
    h: &mut H,
    class: u64,
    unit: u64,
    target: u64,
    mut convert: impl FnMut(&mut H, u64) -> u64,
) {
    let s = UnitContext { h: &mut *h, class, unit };
    let old_player = s.h.owner(target);
    s.h.release(unit);
    hide_conversion(s.h, class, unit);
    let converted = convert(s.h, target);
    let stats = s.h.stats(converted);
    if s.h.area_conversion(unit) {
        let location = s.h.physical_position(converted);
        let near = s.h.nearby(location);
        for &other in near.iter().rev() {
            let complex = s.h.complex_handle(other);
            if complex != 0 && s.h.seen(unit, other) && can_convert(s.h, unit, complex).0 {
                convert(s.h, other);
            }
        }
    }
    let cost = s.h.cost(unit);
    s.h.edit_unit(unit, UnitEdit::SpendFaith(cost));
    if s.h.started(unit) {
        s.h.edit_unit(unit, UnitEdit::ClearConversionStart);
    }
    if let Some(sound) = s.h.conversion_sound(unit, ConversionSource { stats, old_player }) {
        s.h.play_full(sound);
    }
}

#[derive(Clone, Copy)]
struct ConversionSource {
    stats: u64,
    old_player: u64,
}

struct ConversionEffects {
    indicator: u32,
    swirl: u32,
    effects: EffectSource,
}

impl ConversionEffects {
    fn read(world: &crate::World, priest: Option<&crate::world::Unit>) -> Self {
        Self {
            indicator: priest.map_or(0, |u| u.complex.mConversionEffect.mValue),
            swirl: priest.map_or(0, |u| u.complex.mCloaked),
            effects: EffectSource::from_session(&world.shared),
        }
    }

    fn enemy_target(source: super::unit_queries::Target<'_>) -> Option<(u64, Self)> {
        let world = source.world;
        let priest = source.unit()?;
        let goal = world.goals().get(priest.complex.mGoalState?)?;
        if goal.kind != crate::unit_ids::EEUnitGoalKind::kGoalAttackUnit as u8 {
            return None;
        }
        let crate::world::GoalKind::AttackUnit(attack) = &goal.state else { return None };
        let owner = source.view()?.player_in(world)?;
        let other = crate::world::UnitView::from_world_handle(world, attack.target)?.player_in(world)?;
        (owner.handle() != other.handle() && owner.enemy(other.id() as usize) != 0)
            .then(|| (attack.target, Self::read(world, Some(priest))))
    }
}

/// Everything needed to run and trace one attempt after releasing the world.
/// A rule lookup may acquire a separate lock, so copy the purchased levels
/// only for a fully resistant town centre with an eligible priest.
struct ConversionStep {
    input: EeCombatConversionIn,
    random: std::sync::Arc<ee_base::random::RandomStream>,
    trace: FormulaTrace,
}

impl ConversionStep {
    fn prepare(source: super::unit_queries::Target<'_>, target: u64) -> Option<(Self, Option<Vec<u32>>)> {
        use crate::units::cu_records::{FloatField, RecordQuery};
        use crate::units::unit_queries::UnitQueries;

        let world = source.world;
        if crate::world::WorldView::from_world(world).is_some_and(|v| v.in_cinematic()) {
            return None;
        }
        let priest = source.unit()?;
        let tick = world.shared.clock.snapshot();
        let now = tick.as_ref().map_or(0, |p| p.mGameTime as u32);
        let min = source.dispatch().map_or(0, |d| d.class.fields.mMinConversionTime as u32);
        if now.wrapping_sub(priest.complex.mConversionStartTime) < min {
            return None;
        }
        let other = (UnitQueries { unit: target, class: 0 }).resolve(world);
        let resistance = FloatField::ConversionResistance.resolve(world, target);
        let eligible = resistance == 1.
            && !priest
                .unit
                .mUnitClass
                .and_then(|id| world.class(id))
                .is_some_and(|c| c.fields.is_crusader() || c.fields.mCategory as i64 == CATEGORY_BUILDING_PRIEST)
            && other
                .unit()
                .and_then(|u| world.class(u.unit.mUnitClass?))
                .is_some_and(|c| c.fields.mUnitType as i64 == UNIT_TYPE_TOWN_CENTER);
        let levels = if eligible {
            priest
                .rts
                .mPlayer
                .and_then(|id| world.player_by_handle(world.player_handle(id)))
                .map(|p| p.civilization.mPurchasedUpgrades.as_slice().to_vec())
        } else {
            None
        };
        let input = EeCombatConversionIn {
            work_timer: priest.complex.mWorkTimer,
            tick_seconds: tick.map_or(0., |p| p.mTickSeconds),
            resistance,
            adaptation: 0,
            rate: source.stats().map_or(0., |s| s.mConversionRate),
            factor: other.view().and_then(|u| u.player_in(world)).map_or(0., |p| p.player().fields.mConversionFactor),
        };
        Some((
            Self { input, random: world.shared.random.clone(), trace: FormulaTrace::for_session(&world.shared) },
            levels,
        ))
    }
}

trait ConversionHost: UcHost {
    fn power(&self, unit: u64) -> i32;
    fn cost(&mut self, unit: u64) -> i32;
    fn enemy_target(&self, unit: u64) -> Option<(u64, ConversionEffects)>;
    fn release(&mut self, unit: u64);
    fn clear_goals(&mut self, unit: u64);
    fn conversion_effects(&self, unit: u64) -> ConversionEffects;
    fn create_effect(&mut self, effects: &EffectSource, unit: u64, effect: u32, handle: &mut u32) -> bool;
    fn warn(&mut self, unit: u64, target: u64);
    fn conversion_step(&mut self, unit: u64, class: u64, target: u64) -> Option<ConversionStep>;
    fn available(&self, target: u64) -> bool;
    fn owner(&self, unit: u64) -> u64;
    fn stats(&self, unit: u64) -> u64;
    fn area_conversion(&self, unit: u64) -> bool;
    fn nearby(&self, at: [f32; 3]) -> Vec<u64>;
    fn seen(&self, unit: u64, other: u64) -> bool;
    fn started(&self, unit: u64) -> bool;
    fn conversion_sound(&self, unit: u64, source: ConversionSource) -> Option<crate::units::audio::Cue>;
    fn play_full(&mut self, sound: crate::units::audio::Cue);
    fn temple(&self, class: u64) -> bool;
    fn smoke(&self, unit: u64) -> u32;
    fn tower_source(&mut self, unit: u64) -> ([f32; 3], std::sync::Arc<crate::units::audio::Sounds>);
    fn play_tower(&mut self, at: [f32; 3], catalog: &crate::units::audio::Sounds);
    fn destroy(&mut self, provider: Provider, handle: u32);
    fn conversion_input(&mut self, priest: u64, target: u64) -> (EeCombatCanConvertIn, FormulaTrace);
}

/// Missing ammunition skips the damage table.
fn conversion_damage(ammo: i32, lookup: impl FnOnce(i32) -> f32) -> f32 {
    if ammo < 0 {
        0.
    } else {
        lookup(ammo)
    }
}

/// Record the same inputs that determined the answer, including when no flag is written.
fn can_convert<H: ConversionHost + ?Sized>(h: &mut H, priest: u64, target: u64) -> (bool, Option<bool>) {
    let (i, trace) = h.conversion_input(priest, target);
    let o: EeCombatCanConvertOut = decide_can_convert(&i);
    let flag = (o.flag_written != 0).then_some(o.flag != 0);
    h.capture_formula(trace, crate::combat::captured::UnitCapture::CanConvert { input: &i, output: &o });
    (o.result != 0, flag)
}

/// `BasicPriestShowConversionEffects(unit)`: a temple not already showing them starts the tower swirl and smoke
/// effects and plays the tower convert sound.
fn show_conversion<H: ConversionHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    if !h.temple(class) {
        return;
    }
    let state = h.conversion_effects(unit);
    if state.swirl != 0 {
        return;
    }
    let mut handle = 0;
    if h.create_effect(&state.effects, unit, PRIEST_TOWER_EFFECTS[0], &mut handle) {
        h.edit_unit(unit, UnitEdit::Cloaked(handle));
    }
    if h.create_effect(&state.effects, unit, PRIEST_TOWER_EFFECTS[1], &mut handle) {
        h.edit_unit(unit, UnitEdit::GrowTime(handle));
    }
    let (at, catalog) = h.tower_source(unit);
    h.play_tower(at, &catalog);
}

/// The signed swirl handle and unsigned smoke handle have different sentinels.
fn hide_conversion<H: ConversionHost + ?Sized>(h: &mut H, class: u64, unit: u64) {
    if !h.temple(class) {
        return;
    }
    let state = h.conversion_effects(unit);
    let swirl = state.swirl;
    if swirl as i32 > 0 {
        h.destroy(state.effects.provider, swirl);
        h.edit_unit(unit, UnitEdit::Cloaked(0));
    }
    let smoke = h.smoke(unit);
    if smoke != 0 {
        h.destroy(state.effects.provider, smoke);
        h.edit_unit(unit, UnitEdit::GrowTime(0));
    }
}

/// Timer inputs, the store mirror and the USTM digest all belong to a single step.
#[derive(Clone, Copy)]
pub(super) enum TimerStep {
    Combat(i32),
    HealSearch(f32),
    Rotting(i32),
    ResourcesRotting(i32),
}

impl TimerStep {
    #[cfg(test)]
    fn apply_in(self, w: &mut crate::World, handle: u64, capture: bool) -> Option<i32> {
        self.advance(crate::units::step::UnitStep::new(w, handle, capture))
    }

    fn advance(self, frame: crate::units::step::UnitStep<'_>) -> Option<i32> {
        use crate::units::step;
        let step::UnitStep { world: w, handle, key, id, capture } = frame;
        let key = key?;
        let unit = w.units().get(key)?;
        match self {
            Self::Combat(tick) => {
                let reload = unit.complex.mReloadTimer;
                let search = unit.complex.mTargetSearchTimer;
                let writes = w.with_unit_store_ctx(|s, d| {
                    step::combat_countdowns(
                        s,
                        &mut d.unit_notes().reads,
                        id,
                        handle,
                        i64::from(reload),
                        i64::from(search),
                        i64::from(tick),
                    )
                });
                if writes.reload.is_some() || writes.target_search.is_some() {
                    let c = &mut w.units_mut().get_mut(key)?.complex;
                    if let Some(time) = writes.reload {
                        c.mReloadTimer = time as i32;
                    }
                    if let Some(time) = writes.target_search {
                        c.mTargetSearchTimer = time as i32;
                    }
                }
                if capture {
                    // USTM records both timers in order, including skipped writes.
                    for (kind, before, written) in [
                        (STEP_KIND_RELOAD, reload, writes.reload),
                        (STEP_KIND_TARGET_SEARCH, search, writes.target_search),
                    ] {
                        let after = written.map_or(before, |n| n as i32);
                        w.shared.recording.unit_notes().step(
                            kind,
                            id,
                            &[before as u32, tick as u32, u32::from(written.is_some()), after as u32],
                        );
                    }
                }
            }
            Self::HealSearch(tick) => {
                let before = unit.complex.mHealSearchTimer;
                let written = w.with_unit_store_ctx(|s, d| {
                    step::step_heal(s, &mut d.unit_notes().reads, id, handle, before, tick)
                });
                if let Some(time) = written {
                    w.units_mut().get_mut(key)?.complex.mHealSearchTimer = time;
                }
                if capture {
                    w.shared.recording.unit_notes().step(
                        STEP_KIND_HEAL_SEARCH,
                        id,
                        &[
                            before.to_bits(),
                            tick.to_bits(),
                            u32::from(written.is_some()),
                            written.unwrap_or(before).to_bits(),
                        ],
                    );
                }
            }
            Self::Rotting(tick) => {
                let before = unit.complex.mRottingAwayTime;
                let time = w.with_unit_store_ctx(|s, d| {
                    step::step_rotting(s, &mut d.unit_notes().reads, id, handle, i64::from(before), i64::from(tick))
                }) as i32;
                w.units_mut().get_mut(key)?.complex.mRottingAwayTime = time;
                if capture {
                    w.shared.recording.unit_notes().step(
                        STEP_KIND_ROTTING,
                        id,
                        &[before as u32, tick as u32, time as u32],
                    );
                }
                return Some(time);
            }
            Self::ResourcesRotting(tick) => {
                let before = unit.complex.mRottingAwayTime;
                let amount_before = unit.unit.mResourceAmount;
                let (time, amount) = w.with_unit_store_ctx(|s, d| {
                    step::step_resources_rotting(
                        s,
                        &mut d.unit_notes().reads,
                        id,
                        handle,
                        i64::from(before),
                        i64::from(amount_before),
                        i64::from(tick),
                    )
                });
                let dest = w.units_mut().get_mut(key)?;
                if let Some(amount) = amount {
                    dest.unit.mResourceAmount = amount as i32;
                }
                dest.complex.mRottingAwayTime = time as i32;
                if capture {
                    let after = dest.unit.mResourceAmount;
                    w.shared.recording.unit_notes().step(
                        STEP_KIND_RESOURCES_ROTTING,
                        id,
                        &[before as u32, amount_before as u32, tick as u32, time as u32, after as u32],
                    );
                }
            }
        }
        Some(0)
    }

    #[cfg(not(test))]
    fn apply(handle: u64, step: impl FnOnce(i32, f32) -> Self) -> i32 {
        crate::units::step::UnitStep::live(handle, |frame| {
            // Read both fields from the same clock snapshot.
            let (ms, seconds) = crate::world::WorldView::from_world(frame.world)
                .and_then(|view| view.physics())
                .map(|p| (p.mTickTimeMs, p.mTickTime))
                .unwrap_or_default();
            step(ms, seconds).advance(frame).unwrap_or(0)
        })
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use std::os::raw::c_void;

    use crate::units::uc_body::game::Game;
    use crate::units::{audio, cu_body, host_fwd, rec};

    #[derive(Clone, Copy)]
    struct RemovalSource;
    impl crate::units::cu_records::RecordQuery for RemovalSource {
        type Value = (Option<i64>, u32, Arc<crate::world::game_hooks::SharedWorld>);
        fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
            let view = crate::world::UnitView::from_world_handle(world, unit);
            let epoch = view
                .as_ref()
                .and_then(|u| u.player_in(world))
                .and_then(|p| p.player().objects.mTechnologies)
                .map(|id| world.tech().tree_fields(id).mCurrentEpoch as i64);
            (epoch, view.map_or(0, |u| u.id()), world.shared.clone())
        }
    }

    impl crate::units::cu_records::RecordQuery for ConversionSource {
        type Value = Option<audio::Cue>;
        fn resolve(self, world: &crate::World, unit: u64) -> Self::Value {
            // Use the stats saved before area conversions. The target itself
            // may no longer exist by the time the priest has spent faith.
            let link = world.upgrade(self.stats)?.links.mCreationSound.raw() as u64;
            if link == 0 {
                return None;
            }
            let owner = rec::player_handle_in(world, rec::unit_in(world, unit).and_then(|u| u.rts.mPlayer));
            let current =
                crate::world::WorldView::from_world(world).and_then(|v| v.current_player()).map_or(0, |p| p.handle());
            (owner == current || self.old_player == current).then(|| audio::Cue::new(world, link))
        }
    }

    impl CitizenHost for Game {
        fn prepare_research(&mut self, unit: u64) -> Option<bool> {
            crate::units::step::UnitStep::live(unit, |step| step.prepare_research())
        }
        fn research(&mut self, unit: u64, technology: i64) {
            crate::units::tech_cases::research_unit(unit, technology);
        }
        fn removal_media(&mut self, unit: u64) -> RemovalMedia {
            use crate::units::cu_records::RecordQuery;
            let (epoch, _, assets) = RemovalSource.live(unit);
            let handle = assets.sounds.handle(host_fwd::epoch_sound(epoch.unwrap_or_default() as i32, false)) as u64;
            let sound = audio::Cue { catalog: assets.sounds.clone(), handle };
            let media = epoch
                .and_then(|epoch| {
                    let epochs = &crate::tech::civ::rules().epochs;
                    epochs.get((epoch.max(0) as usize).min(epochs.len().saturating_sub(1))).cloned()
                })
                .unwrap_or_default();
            RemovalMedia { sound, media, effects: EffectSource::from_session(&assets) }
        }
        fn thunder_sound(&self, unit: u64, every: u32) -> Option<audio::Cue> {
            use crate::units::cu_records::RecordQuery;
            let (epoch, id, assets) = RemovalSource.live(unit);
            if !thunder_due(id, every) {
                return None;
            }
            let handle = assets.sounds.handle(host_fwd::epoch_sound(epoch.unwrap_or_default() as i32, true)) as u64;
            Some(audio::Cue { catalog: assets.sounds.clone(), handle })
        }
        fn place_effect(&mut self, effects: &EffectSource, id: u32, [x, y, z]: [f32; 3]) {
            use crate::world::effects::{EffectPlace, EffectRequest};
            effects.provider.create(&EffectRequest {
                graphic_effect: effects.catalog.get(id) as u64,
                place: EffectPlace::Placed { at: ee_base::math::types::Ge3DPoint { x, y, z } },
            });
        }
        fn sound_at(&self, at: [f32; 3]) -> [f32; 3] {
            crate::units::uu_ffi::compute_sound(1., at)
        }
        fn advance_work(&mut self, unit: u64) -> Option<i32> {
            use crate::units::eu_more::UnitRecords;
            self.records.records(|world| {
                let id = world.units().id_of_handle(unit)?;
                let timer = world.units().get(id)?.complex.mWorkTimer;
                let tick = if timer > 0 { world.shared.clock.snapshot().map_or(0, |p| p.mTickTimeMs) } else { 0 };
                let fields = &mut world.units_mut().get_mut(id)?.complex;
                advance_work_timer(timer, tick, |value| fields.mWorkTimer = value)
            })
        }
        fn work_timer(&self, unit: u64) -> i32 {
            rec::with_unit(unit, |u| u.complex.mWorkTimer).unwrap_or_default()
        }
        fn work(&mut self, goal: u64, unit: u64) {
            crate::units::goal_obj::invoke_in(
                &crate::astar::world_view::RegisteredWorld,
                goal,
                crate::units::rust_goal::GoalAction::Work,
                (unit, 0),
            );
        }
        fn fanaticism(&mut self, unit: u64) {
            crate::units::cu_life::pulse_live_colors(unit);
        }
        fn research_step(&self, unit: u64) -> Option<(i32, i32, bool)> {
            crate::units::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(|source| {
                let u = source.unit()?;
                (i64::from(u.complex.mCurrentResearch) != TECH_NONE).then(|| {
                    (
                        u.complex.mProductionTime,
                        source.world.shared.clock.snapshot().map_or(0, |p| p.mTickTimeMs),
                        source.owner().is_some_and(|p| p.fields.mInstantBuild),
                    )
                })
            })
        }
        fn due_research(&mut self, unit: u64) -> Option<(i64, bool)> {
            crate::units::tech_cases::due_research(unit)
        }
    }

    impl ConversionHost for Game {
        fn power(&self, unit: u64) -> i32 {
            rec::with_unit(unit, |u| u.complex.mPower).unwrap_or_default()
        }
        fn cost(&mut self, unit: u64) -> i32 {
            crate::units::uc_host_fwd::conversion_cost(unit)
        }
        fn enemy_target(&self, unit: u64) -> Option<(u64, ConversionEffects)> {
            crate::units::unit_queries::UnitQueries { unit, class: 0 }.inspect_target(ConversionEffects::enemy_target)
        }
        fn release(&mut self, unit: u64) {
            crate::units::cu_world::release_conversion_effect(&mut cu_body::game::Game::default(), unit);
        }
        fn clear_goals(&mut self, unit: u64) {
            crate::units::cu_life::clear_goals(&mut cu_body::game::Game::default(), unit, 0);
        }
        fn conversion_effects(&self, unit: u64) -> ConversionEffects {
            crate::units::unit_queries::UnitQueries { unit, class: 0 }.inspect_link(ConversionEffects::read)
        }
        fn create_effect(&mut self, effects: &EffectSource, unit: u64, effect: u32, handle: &mut u32) -> bool {
            let created =
                host_fwd::create_unit_effect(effects.provider, unit, effects.catalog.get(effect) as u64, false);
            if !created.handle.is_none() {
                *handle = created.handle.0;
            }
            created.result == 0
        }
        fn warn(&mut self, unit: u64, target: u64) {
            crate::units::player_events::UnitAlert::Conversion(unit).post(target);
        }
        fn conversion_step(&mut self, unit: u64, class: u64, target: u64) -> Option<ConversionStep> {
            let queries = crate::units::unit_queries::UnitQueries { unit, class };
            let (mut step, levels) = queries.inspect_target(|source| ConversionStep::prepare(source, target))?;
            if let Some(levels) = levels {
                let power = crate::tech_consts::EECivPowerID::kCivPowerAdaptation as i32;
                step.input.adaptation = i32::from(crate::tech::civ::ee_tech_civ_has_power(&levels, power));
            }
            Some(step)
        }
        fn available(&self, target: u64) -> bool {
            // The random draw can call the trace hook. Read the target again afterwards.
            crate::units::unit_queries::UnitQueries { unit: target, class: 0 }.inspect_target(|other| {
                let linked = other
                    .unit()
                    .filter(|u| u.rts.mTileNode.is_some())
                    .and_then(|u| other.world.units().get(u.unit.mComplexUnit?));
                linked.is_none_or(|u| !u.complex.mIsDisabled || matches!(u.complex.mDisabledReason, 0x1a | 0x1c))
            })
        }
        fn owner(&self, unit: u64) -> u64 {
            crate::units::unit_queries::UnitQueries { unit, class: 0 }
                .inspect_target(|t| rec::player_handle_in(t.world, t.unit().and_then(|u| u.rts.mPlayer)))
        }
        fn stats(&self, unit: u64) -> u64 {
            rec::with_unit(unit, |u| crate::ids::StatsHandle::opt_u64(u.unit.mStats)).unwrap_or_default()
        }
        fn area_conversion(&self, unit: u64) -> bool {
            crate::world::RecordRead::scope(|t| {
                Some(rec::unit_view(t, unit)?.player()?.player().fields.mAreaConversion)
            })
            .unwrap_or(false)
        }
        fn nearby(&self, at: [f32; 3]) -> Vec<u64> {
            let radius = ee_data::tables::ee_data_world_entry(35).mFloatValue;
            crate::units::uu_ffi::units_near(at, radius)
        }
        fn seen(&self, unit: u64, other: u64) -> bool {
            crate::world::RecordRead::scope(|t| {
                let player = rec::unit_view(t, unit).and_then(|u| u.player());
                let pid = player.as_ref().map_or(0, |p| p.id() as usize);
                rec::unit_view(t, other).and_then(|u| u.tile()).is_some_and(|tile| tile.visibility(pid) > 1)
                    || player.is_some_and(|p| p.sees_all())
            })
        }
        fn started(&self, unit: u64) -> bool {
            rec::with_unit(unit, |u| u.complex.mConversionStartTime != 0).unwrap_or(false)
        }
        fn conversion_sound(&self, unit: u64, source: ConversionSource) -> Option<audio::Cue> {
            use crate::units::cu_records::RecordQuery;
            source.live(unit)
        }
        fn play_full(&mut self, sound: audio::Cue) {
            sound.play(audio::Playback::Once([1., 0., 1.]));
        }
        fn temple(&self, class: u64) -> bool {
            rec::with_class(class, |c| c.category() as i64 == CATEGORY_BUILDING_PRIEST).unwrap_or(false)
        }
        fn smoke(&self, unit: u64) -> u32 {
            rec::with_unit(unit, |u| u.complex.mGrowTime).unwrap_or_default()
        }
        fn tower_source(&mut self, unit: u64) -> ([f32; 3], std::sync::Arc<audio::Sounds>) {
            crate::units::unit_geom::geometry_for(&crate::astar::world_view::RegisteredWorld, unit, |world, view| {
                Some((crate::units::unit_geom::position(view), world.shared.sounds.clone()))
            })
            .expect("a live unit")
        }
        fn play_tower(&mut self, at: [f32; 3], catalog: &audio::Sounds) {
            let sound = catalog.handle(crate::game_ids::EESoundID::kSoundPriestTowerConvert as u32);
            let params = crate::units::uu_ffi::compute_sound(catalog.volume(sound as u64), at);
            catalog.play(sound, audio::Playback::Once(params));
        }
        fn destroy(&mut self, provider: Provider, handle: u32) {
            provider.destroy(crate::world::effects::EffectHandle(handle));
        }
        fn conversion_input(&mut self, priest: u64, target: u64) -> (EeCombatCanConvertIn, FormulaTrace) {
            use crate::units::{host_fwd, rec, uc_host_fwd};
            let (cost, trace) = uc_host_fwd::conversion_cost_and_trace(priest);
            let mut i = EeCombatCanConvertIn { cost, same_category: 1, ..Default::default() };
            // The class and player queries may call other simulation bodies. Keep
            // their order and never hold a mutable world borrow across them.
            crate::world::RecordRead::scope(|t| {
                let query = crate::units::unit_queries::UnitQueries { unit: priest, class: 0 };
                let (p, u, pc, tc) = query.inspect_target(|ctx| {
                    let world = ctx.world;
                    let p = rec::unit_view_in(t, world, priest);
                    let u = rec::unit_view_in(t, world, target);
                    let pc = p.as_ref().and_then(|v| v.class_in(world));
                    let tc = u.as_ref().and_then(|v| v.class_in(world));
                    if let (Some(source), Some(dest)) = (&pc, &tc) {
                        i.damage = conversion_damage(source.unit_class().fields.mAmmoType, |ammo| {
                            world.unit_classes().damage_factor(dest.family() as i32, ammo)
                        });
                    }
                    (p, u, pc, tc)
                });
                if let Some(p) = &p {
                    [i.priest_x, i.priest_y, i.priest_z] = p.location();
                }
                if let Some(u) = &u {
                    [i.target_x, i.target_y, i.target_z] = u.location();
                }
                let (Some(p), Some(u)) = (p, u) else { return };
                let category = pc.as_ref().map_or(0, |c| c.category() as i64);
                i.crusader = i32::from(pc.as_ref().is_some_and(|c| c.unit_class().fields.is_crusader()));
                i.building_priest = i32::from(category == CATEGORY_BUILDING_PRIEST);
                i.adaptation =
                    host_fwd::has_power(priest, crate::tech_consts::EECivPowerID::kCivPowerAdaptation as i32) as i32;
                let (owner, other) = (p.player(), u.player());
                i.same_player =
                    i32::from(owner.as_ref().map_or(0, |x| x.handle()) == other.as_ref().map_or(0, |x| x.handle()));
                if let (Some(owner), Some(other)) = (&owner, &other) {
                    i.enemy = i32::from(owner.enemy(other.id() as usize) != 0);
                }
                if let Some(stats) = p.stats() {
                    let fields = &stats.upgrade().fields;
                    i.conversion_rate = fields.mConversionRate;
                    i.converts_priests = i32::from(fields.mConvertsPriests);
                    i.converts_buildings = i32::from(fields.mConvertsBuildings);
                    i.range = stats.range();
                }
                let fields = u.complex_fields();
                i.target_disabled = i32::from(fields.mIsDisabled);
                i.target_protected = i32::from(fields.mIsDisabled && matches!(fields.mDisabledReason, 0x1a | 0x1c));
                i.resistance = u.stats().map_or(0., |stats| stats.upgrade().fields.mConversionResistance);
                i.target_hit_points = u.hit_points() as i32;
                if let Some(c) = &tc {
                    let ty = c.unit_type() as i64;
                    i.target_town_center = i32::from(ty == UNIT_TYPE_TOWN_CENTER);
                    i.target_settlement = i32::from(ty == UNIT_TYPE_SETTLEMENT);
                    i.attackable = i32::from(!c.unit_class().fields.mIsFlare);
                    i.target_cyber = i32::from(c.unit_class().fields.mIsCyber);
                    let cat = c.category();
                    i.target_land_priest = i32::from(cat as i64 == CATEGORY_LAND_PRIEST);
                    i.target_land_building = i32::from(crate::units::cls_dispatch::is_land_building(cat as usize));
                }
                i.same_category = i32::from(category == tc.as_ref().map_or(0, |c| c.category() as i64));
                i.power = p.power() as i32;
                i.at_copper = i32::from(
                    owner.and_then(|x| x.tech_tree()).is_some_and(|tree| tree.current_epoch() >= TECH_EPOCH_COPPER),
                );
                i.priest_cyber = i32::from(pc.is_some_and(|c| c.unit_class().fields.mIsCyber));
                i.shielded = i32::from(crate::units::u12a_small::has_effect(
                    &mut crate::units::cu_body::game::Game::default(),
                    target,
                    4,
                ));
            });
            (i, trace)
        }
    }

    pub fn play_effect(unit: u64, technology: i32) {
        play_unit_effect(&mut Game::default(), 0, unit, i64::from(technology));
    }

    pub(crate) fn citizen(class: u64, unit: u64) {
        update_citizen(&mut Game::default(), class, unit);
    }

    pub(crate) fn hide_effects(class: u64, unit: u64) {
        hide_conversion(&mut Game::default(), class, unit);
    }

    pub(crate) fn heal_search(unit: u64) {
        TimerStep::apply(unit, |_, seconds| TimerStep::HealSearch(seconds));
    }
    pub(crate) fn rotting_time(unit: u64) -> i32 {
        TimerStep::apply(unit, |ms, _| TimerStep::Rotting(ms))
    }
    pub(crate) fn resources_rotting(unit: u64) {
        TimerStep::apply(unit, |ms, _| TimerStep::ResourcesRotting(ms));
    }

    /// Both temple and basic priest updates end with this action. Each target
    /// observes the current owner after any effects from earlier conversions.
    pub(crate) fn convert_due(class: u64, unit: u64, mut commands: impl FnMut(crate::units::uu_body::UnitAction)) {
        update_conversion(&mut Game::default(), class, unit, |h, target| {
            // Resolve the same live or staged owner as creation and use the
            // player's actual ID, which can differ from its staging slot.
            let id = i64::from(h.unit_player_id(unit));
            crate::units::uu_body::game::convert(target, id, true, &mut commands)
        });
    }

    /// No host statement can intervene between a unit's reload and target-search countdowns.
    pub(crate) fn combat_timers(unit: u64) {
        TimerStep::apply(unit, |ms, _| TimerStep::Combat(ms));
    }

    /// The shield status belongs to this query. Cyber units skip the shield check.
    pub(crate) fn conversion(priest: u64, target: u64) -> (bool, Option<bool>) {
        can_convert(&mut Game::default(), priest, target)
    }

    /// `EECanConvert(priest, target, flag)`: whether the priest can convert the target now; `flag` written when the
    /// decision writes it.
    pub fn ee_units_ucp_can_convert(priest: *mut c_void, target: *mut c_void, flag: &mut bool) -> bool {
        let (result, written) = conversion(priest as usize as u64, target as usize as u64);
        if let Some(value) = written {
            *flag = value;
        }
        result
    }
}

#[cfg(test)]
#[path = "ucp_people_tests.rs"]
mod tests;
