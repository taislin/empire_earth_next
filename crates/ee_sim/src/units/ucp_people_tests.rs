use super::*;
use crate::units::uc_mock::Mock;

#[derive(Default)]
struct Citizen {
    base: Mock,
    goals: Vec<u8>,
    research: i64,
    due: Option<(i64, bool)>,
    due_reads: usize,
    completed: Vec<i64>,
    placed: Vec<u32>,
    sounds: Vec<(u64, [f32; 3])>,
    timer: i32,
    worked: bool,
    fanaticism: bool,
}

impl UcHost for Citizen {
    fn living(&mut self, unit: u64) -> bool {
        self.base.living(unit)
    }
    fn instant_build(&self, unit: u64) -> bool {
        self.base.instant_build(unit)
    }
    fn production_time(&self, unit: u64) -> i32 {
        self.base.production_time(unit)
    }

    fn stop_unit_effect(&mut self, u: u64) {
        self.base.stop_unit_effect(u)
    }
    fn unit_command(&mut self, u: u64) -> u32 {
        self.base.unit_command(u)
    }
    fn tick_ms(&mut self) -> i32 {
        self.base.tick_ms()
    }
    fn start_unit_action(&mut self, u: u64, a: u32) {
        self.base.start_unit_action(u, a)
    }
    fn unit_action_changed(&mut self, u: u64) {
        self.base.unit_action_changed(u)
    }
    fn class_action_changed(&mut self, c: u64, u: u64) {
        self.base.class_action_changed(c, u)
    }

    fn world_position(&mut self, unit: u64) -> [f32; 3] {
        self.base.world_position(unit)
    }
    fn current_goal(&mut self, unit: u64) -> u64 {
        self.base.current_goal(unit)
    }
    fn edit_unit(&mut self, unit: u64, edit: UnitEdit) {
        self.base.edit_unit(unit, edit)
    }
}

impl CitizenHost for Citizen {
    fn prepare_research(&mut self, unit: u64) -> Option<bool> {
        if !self.living(unit) {
            return None;
        }
        let stop = self.goals.iter().copied().rev().any(idle_for_goal);
        self.edit_unit(unit, UnitEdit::ClearResourceAmount);
        Some(stop)
    }
    fn research(&mut self, _: u64, tech: i64) {
        self.completed.push(tech);
    }
    fn removal_media(&mut self, _: u64) -> RemovalMedia {
        RemovalMedia {
            media: ee_data::generated::rules_gen::EpochMedia {
                removal_effects: vec![8, 9],
                removal_pitch_offset: -3.,
                removal_thunder_every: 2,
                ..Default::default()
            },
            sound: crate::units::audio::Cue::mock(5),
            effects: Default::default(),
        }
    }
    fn thunder_sound(&self, _: u64, every: u32) -> Option<crate::units::audio::Cue> {
        thunder_due(self.base.number, every).then(|| crate::units::audio::Cue::mock(6))
    }
    fn place_effect(&mut self, _: &EffectSource, id: u32, _: [f32; 3]) {
        self.placed.push(id);
    }
    fn sound_at(&self, _: [f32; 3]) -> [f32; 3] {
        [0.5, 0., 1.]
    }
    fn play_sound(&mut self, sound: crate::units::audio::Cue, params: [f32; 3]) {
        self.sounds.push((sound.handle, params));
    }
    fn advance_work(&mut self, unit: u64) -> Option<i32> {
        advance_work_timer(self.timer, self.base.clock.ms, |value| {
            self.timer = value;
            self.edit_unit(unit, UnitEdit::WorkTimer(value));
        })
    }
    fn work_timer(&self, _: u64) -> i32 {
        self.timer
    }
    fn work(&mut self, goal: u64, unit: u64) {
        assert_eq!((goal, unit), (9, 2));
        self.worked = true;
        self.timer = 300;
    }
    fn fanaticism(&mut self, _: u64) {
        self.fanaticism = true;
    }
    fn research_step(&self, unit: u64) -> Option<(i32, i32, bool)> {
        assert!(self.fanaticism);
        (self.research != TECH_NONE)
            .then(|| (self.base.production_time(unit), self.base.clock.ms, self.instant_build(unit)))
    }
    fn due_research(&mut self, _: u64) -> Option<(i64, bool)> {
        self.due_reads += 1;
        self.due
    }
}

#[test]
fn a_researched_effect_idles_a_unit_with_other_goals_and_spares_a_survivor() {
    let mut h = Citizen { base: Mock::default().with_life(&[true, true]), goals: vec![4, 1], ..Default::default() };
    play_unit_effect(&mut h, 1, 2, 77);
    assert_eq!(h.base.start_actions, [(2, ACTION_IDLE)]);
    assert_eq!(h.completed, [77]);
    assert_eq!(h.base.stopped_effects, [2]);
    assert_eq!(h.base.life_reads, [2, 2]);
    assert!(h.placed.is_empty() && h.sounds.is_empty());
}

#[test]
fn a_unit_removed_by_its_research_gets_the_epoch_media() {
    let mut h = Citizen {
        base: Mock::default().with_life(&[true, false]).with_number(4),
        goals: vec![2, 7, 10],
        ..Default::default()
    };
    play_unit_effect(&mut h, 1, 2, 77);
    assert!(h.base.start_actions.is_empty());
    assert_eq!(h.placed, [8, 9]);
    assert_eq!(h.sounds, [(5, [0.5, 0., -1.]), (6, [0.5, 0., 1.])]);
}

#[test]
fn work_timer_skips_disabled_work_and_preserves_signed_overshoot() {
    for (timer, tick, stored, due) in [
        (-1, 10, None, None),
        (0, 10, None, Some(0)),
        (1, 0, Some(0), Some(0)),
        (10, 2, Some(8), None),
        (10, 12, Some(0), Some(-2)),
    ] {
        let mut update = None;
        assert_eq!(advance_work_timer(timer, tick, |next| update = Some(next)), due);
        assert_eq!(update, stored);
    }
}

#[test]
fn the_work_timer_counts_down_and_a_due_gather_is_worked() {
    let mut h = Citizen {
        base: Mock::default().with_ms(100).with_command(ACTION_GATHER_RESOURCE).with_goal(9),
        timer: 50,
        research: TECH_NONE,
        ..Default::default()
    };
    update_citizen(&mut h, 1, 2);
    assert!(matches!(h.base.edits.as_slice(), [(_, 2, UnitEdit::WorkTimer(0)), (_, 2, UnitEdit::WorkTimer(250))]));
    assert!(h.worked && h.fanaticism);
    assert_eq!(h.due_reads, 0);
}

#[test]
fn a_due_research_finishes_and_a_bundeswehr_tech_plays_its_effect() {
    let mut h = Citizen { research: 400, due: Some((400, true)), ..Default::default() };
    update_citizen(&mut h, 1, 2);
    assert!(h.completed.is_empty());
    assert!(!h.base.life_reads.is_empty());
    let mut h = Citizen {
        base: Mock::default().with_life(&[true]),
        research: 400,
        due: Some((400, true)),
        ..Default::default()
    };
    update_citizen(&mut h, 1, 2);
    assert_eq!(h.completed, [400]);
    let mut h = Citizen {
        base: Mock::default().with_production(5000).with_ms(100),
        research: 400,
        due: Some((400, false)),
        ..Default::default()
    };
    update_citizen(&mut h, 1, 2);
    assert_eq!(h.due_reads, 0);
    h.base = h.base.with_instant_build();
    update_citizen(&mut h, 1, 2);
    assert_eq!(h.completed, [400]);
}

#[derive(Default)]
struct Priest {
    base: Mock,
    enemy: bool,
    indicator: u32,
    late: bool,
    area: bool,
    temple: bool,
    swirl: u32,
    smoke: u32,
    replace_smoke: Option<u32>,
    conversion_checks: Vec<u64>,
    events: Vec<Event>,
}
#[derive(Debug, PartialEq)]
enum Event {
    Release,
    Clear,
    Warn(u64),
    Timer,
    Effect(u64, u32),
    Converted(u64),
    Spend(i32),
    Play(u64),
    Tower,
    Destroy(u32),
}
use Event::*;
impl UcHost for Priest {
    fn cinematic(&self) -> bool {
        self.base.cinematic()
    }
    fn has_tile_node(&self, u: u64) -> bool {
        self.base.has_tile_node(u)
    }

    fn tick_ms(&mut self) -> i32 {
        self.base.tick_ms()
    }
    fn start_unit_action(&mut self, u: u64, a: u32) {
        self.base.start_unit_action(u, a)
    }
    fn unit_action_changed(&mut self, u: u64) {
        self.base.unit_action_changed(u)
    }
    fn class_action_changed(&mut self, c: u64, u: u64) {
        self.base.class_action_changed(c, u)
    }

    fn world_position(&mut self, unit: u64) -> [f32; 3] {
        self.base.world_position(unit)
    }
    fn physical_position(&mut self, unit: u64) -> [f32; 3] {
        self.base.physical_position(unit)
    }
    fn current_goal(&mut self, unit: u64) -> u64 {
        self.base.current_goal(unit)
    }
    fn complex_handle(&mut self, unit: u64) -> u64 {
        self.base.complex_handle(unit)
    }
    fn edit_unit(&mut self, unit: u64, edit: UnitEdit) {
        match edit {
            UnitEdit::ConversionEffect(id) => self.indicator = id,
            UnitEdit::Cloaked(id) => self.swirl = id,
            UnitEdit::GrowTime(id) => self.smoke = id,
            UnitEdit::SpendFaith(cost) => self.events.push(Spend(cost)),
            _ => {}
        }
        self.base.edit_unit(unit, edit);
    }
    fn capture_formula(&mut self, trace: FormulaTrace, r: crate::combat::captured::UnitCapture<'_>) {
        self.base.capture_formula(trace, r);
    }
}
impl ConversionHost for Priest {
    fn power(&self, _: u64) -> i32 {
        5
    }
    fn cost(&mut self, _: u64) -> i32 {
        5
    }
    fn enemy_target(&self, unit: u64) -> Option<(u64, ConversionEffects)> {
        self.enemy.then(|| (7, self.conversion_effects(unit)))
    }
    fn release(&mut self, _: u64) {
        self.events.push(Release);
    }
    fn clear_goals(&mut self, _: u64) {
        self.events.push(Clear);
    }
    fn conversion_effects(&self, _: u64) -> ConversionEffects {
        ConversionEffects { indicator: self.indicator, swirl: self.swirl, effects: Default::default() }
    }
    fn create_effect(&mut self, _: &EffectSource, unit: u64, effect: u32, handle: &mut u32) -> bool {
        self.events.push(Effect(unit, effect));
        *handle = effect + 1;
        true
    }
    fn warn(&mut self, _: u64, target: u64) {
        self.events.push(Warn(target))
    }
    fn conversion_step(&mut self, _: u64, _: u64, _: u64) -> Option<ConversionStep> {
        if self.cinematic() || !self.late {
            return None;
        }
        self.events.push(Timer);
        let random = ee_base::random::RandomStream::default();
        random.set_trace(Some(std::sync::Arc::new(|_, _| panic!("conversion is not due"))));
        Some(ConversionStep {
            input: EeCombatConversionIn { work_timer: 60, tick_seconds: self.base.clock.seconds, ..Default::default() },
            random: std::sync::Arc::new(random),
            trace: Default::default(),
        })
    }
    fn available(&self, _: u64) -> bool {
        unreachable!()
    }
    fn owner(&self, _: u64) -> u64 {
        3
    }
    fn stats(&self, unit: u64) -> u64 {
        assert_eq!(unit, 50);
        60
    }
    fn area_conversion(&self, _: u64) -> bool {
        self.area
    }
    fn nearby(&self, _: [f32; 3]) -> Vec<u64> {
        vec![11, 12]
    }
    fn seen(&self, _: u64, _: u64) -> bool {
        true
    }
    fn started(&self, _: u64) -> bool {
        false
    }
    fn conversion_sound(
        &self,
        _: u64,
        ConversionSource { stats, old_player }: ConversionSource,
    ) -> Option<crate::units::audio::Cue> {
        assert_eq!(stats, 60);
        assert_eq!(old_player, 3);
        Some(crate::units::audio::Cue::mock(70))
    }
    fn play_full(&mut self, sound: crate::units::audio::Cue) {
        self.events.push(Play(sound.handle))
    }
    fn temple(&self, _: u64) -> bool {
        self.temple
    }
    fn smoke(&self, _: u64) -> u32 {
        self.smoke
    }
    fn tower_source(&mut self, unit: u64) -> ([f32; 3], std::sync::Arc<crate::units::audio::Sounds>) {
        (self.world_position(unit), Default::default())
    }
    fn play_tower(&mut self, _: [f32; 3], _: &crate::units::audio::Sounds) {
        self.events.push(Tower)
    }
    fn destroy(&mut self, _: Provider, handle: u32) {
        self.events.push(Destroy(handle));
        if let Some(replacement) = self.replace_smoke.take() {
            self.smoke = replacement;
        }
    }
    fn conversion_input(&mut self, priest: u64, target: u64) -> (EeCombatCanConvertIn, FormulaTrace) {
        assert_eq!(priest, 2);
        self.conversion_checks.push(target);
        (EeCombatCanConvertIn { target_hit_points: target as i32, ..Default::default() }, Default::default())
    }
}
fn convert(h: &mut Priest, target: u64) -> u64 {
    h.events.push(Converted(target));
    50
}

#[test]
fn conversion_uses_the_enemy_gameplay_id_and_rejects_a_retired_attack_goal() {
    use crate::ids::PlayerId;
    use crate::world::{GoalKind, Player, Unit, World};
    let mut world = World::new();
    let mine = PlayerId::new(1).unwrap();
    let theirs = PlayerId::new(2).unwrap();
    let mut player = Box::new(Player::new());
    player.saved.mEnemies.fill(0);
    player.saved.mEnemies[5] = 1;
    world.set_player(mine, player);
    let mut enemy = Box::new(Player::new());
    enemy.rts.mPlayerID = 5;
    world.set_player(theirs, enemy);
    let mut other = Box::new(Unit::new(true));
    other.rts.mPlayer = Some(theirs);
    let (_, target) = world.units_mut().insert(other, true);
    let goal = world.goals_mut().alloc(crate::unit_ids::EEUnitGoalKind::kGoalAttackUnit as u8, true, 0);
    world.goals_mut().get_mut(goal).unwrap().state =
        GoalKind::AttackUnit(crate::combat::goal_attack::EeCombatAttackGoal { target, ..Default::default() });
    let mut priest = Box::new(Unit::new(true));
    priest.rts.mPlayer = Some(mine);
    priest.complex.mGoalState = Some(goal);
    priest.complex.mConversionEffect.mValue = 77;
    let (_, unit) = world.units_mut().insert(priest, true);
    let query = crate::units::unit_queries::UnitQueries { unit, class: 0 };
    let read = |world: &World| {
        ConversionEffects::enemy_target(query.resolve(world)).map(|(t, fx)| {
            assert!(Arc::ptr_eq(&fx.effects.catalog, &world.shared.graphic_effects));
            (t, fx.indicator)
        })
    };
    assert_eq!(read(&world), Some((target, 77)));
    world.player_mut(mine).unwrap().saved.mEnemies[5] = 0;
    assert_eq!(read(&world), None);
    world.player_mut(mine).unwrap().saved.mEnemies[5] = 1;
    world.goals_mut().remove(goal);
    assert_eq!(read(&world), None);
}

#[test]
fn a_priest_stops_converting_an_ally() {
    let mut h = Priest::default();
    update_conversion(&mut h, 1, 2, convert);
    assert_eq!(h.events, [Release, Clear]);
    assert_eq!(h.base.start_actions, [(2, ACTION_IDLE)]);
}

#[test]
fn a_priest_warns_the_owner_then_waits_out_the_minimum_time() {
    let mut h = Priest { enemy: true, indicator: u32::MAX, ..Default::default() };
    update_conversion(&mut h, 1, 2, convert);
    let effect = crate::game_ids::EEGraphicEffectID::kGraphicEffectPriestConversionIndiator as u32;
    assert_eq!(h.events, [Effect(7, effect), Warn(7)]);
    assert_eq!(h.indicator, effect + 1);
}
#[test]
fn conversion_uses_the_dispatch_class_and_the_owning_world_clock_across_wrap() {
    use crate::ids::ClassId;
    use crate::units::unit_queries::UnitQueries;
    use crate::world::{Unit, UnitClass, World};

    let mut world = World::new();
    let mut dispatch = UnitClass::new();
    dispatch.fields.mMinConversionTime = 5;
    let class = world.unit_classes_mut().insert(ClassId::new(1), dispatch);
    let mut priest = Box::new(Unit::new(true));
    priest.complex.mWorkTimer = 731;
    priest.complex.mConversionStartTime = u32::MAX - 2;
    let (id, unit) = world.units_mut().insert(priest, false);
    let query = UnitQueries { unit, class };
    world.shared.clock.update(|tick| {
        tick.mGameTime = 1;
        tick.mTickSeconds = 0.25;
    });
    world.shared.clock.publish();
    assert!(ConversionStep::prepare(query.resolve(&world), 0).is_none());
    world.shared.clock.update(|tick| tick.mGameTime = 2);
    let (step, levels) = ConversionStep::prepare(query.resolve(&world), 0).unwrap();
    assert_eq!(step.input.work_timer, 731);
    assert_eq!(step.input.tick_seconds, 0.25);
    assert!(std::sync::Arc::ptr_eq(&step.random, &world.shared.random));
    assert!(levels.is_none());
    let _removed = world.units_mut().remove(id).unwrap();
    assert!(ConversionStep::prepare(query.resolve(&world), 0).is_none());
}

#[test]
fn a_conversion_not_due_advances_the_work_timer() {
    let mut h = Priest { enemy: true, late: true, base: Mock::default().with_seconds(0.125), ..Default::default() };
    update_conversion(&mut h, 1, 2, convert);
    assert!(h.base.edited(2, UnitEdit::WorkTimer(185)));
    assert_eq!(h.events, [Timer]);
}
#[test]
fn a_conversion_converts_and_spends_the_faith() {
    let mut h = Priest::default();
    convert_target(&mut h, 1, 2, 7, convert);
    assert_eq!(h.events, [Release, Converted(7), Spend(5), Play(70)]);
}
#[test]
fn area_conversion_walks_the_seen_units_backwards() {
    let mut h = Priest { area: true, base: Mock::default().with_complex(13), ..Default::default() };
    convert_target(&mut h, 1, 2, 7, convert);
    assert_eq!(h.base.conversion_records.len(), 2);
    assert_eq!(h.base.complex_reads, [12, 11]);
    assert_eq!(h.conversion_checks, [13, 13]);
}
#[test]
fn can_convert_records_its_decision() {
    let mut h = Priest::default();
    let (result, _) = can_convert(&mut h, 2, 7);
    assert!(!result);
    let [(input, output)] = h.base.conversion_records.as_slice() else { panic!("expected a single CBCN record") };
    assert_eq!(input.target_hit_points, 7);
    assert_eq!(*output, decide_can_convert(input));
}

#[test]
fn missing_ammo_skips_the_damage_table() {
    assert_eq!(conversion_damage(-1, |_| panic!("invalid column")), 0.);
    assert_eq!(
        conversion_damage(0, |ammo| {
            assert_eq!(ammo, 0);
            1.25
        }),
        1.25
    );
}

#[test]
fn only_a_temple_shows_and_hides_its_tower_effects() {
    let mut h = Priest::default();
    show_conversion(&mut h, 1, 2);
    hide_conversion(&mut h, 1, 2);
    assert!(h.events.is_empty());
    h.temple = true;
    show_conversion(&mut h, 1, 2);
    show_conversion(&mut h, 1, 2);
    assert_eq!(h.events, [Effect(2, 0xd9), Effect(2, 0xda), Tower]);
    assert_eq!(h.base.position_reads.iter().map(|&(_, u)| u).collect::<Vec<_>>(), [2]);
    hide_conversion(&mut h, 1, 2);
    assert_eq!(&h.events[3..], [Destroy(0xda), Destroy(0xdb)]);
    assert_eq!((h.swirl, h.smoke), (0, 0));
}

#[test]
fn tower_cleanup_rereads_smoke_after_the_first_destroy_callback() {
    let mut h = Priest { temple: true, swirl: 7, smoke: 8, replace_smoke: Some(11), ..Default::default() };
    hide_conversion(&mut h, 1, 2);
    assert_eq!(h.events, [Destroy(7), Destroy(11)]);
    assert_eq!((h.swirl, h.smoke), (0, 0));
}

#[test]
fn temple_handles_preserve_the_signed_swirl_sentinel() {
    let mut h = Priest { temple: true, swirl: u32::MAX, smoke: u32::MAX, ..Default::default() };
    hide_conversion(&mut h, 1, 2);
    assert_eq!(h.events, [Destroy(u32::MAX)]);
    assert_eq!((h.swirl, h.smoke), (u32::MAX, 0));
}

#[test]
fn the_timers_step_and_note_while_capturing() {
    let mut w = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.rts.mUnitID = 42;
    unit.complex.mReloadTimer = 250;
    unit.complex.mTargetSearchTimer = 0;
    unit.complex.mRottingAwayTime = 250;
    unit.complex.mHealSearchTimer = 1.5;
    unit.unit.mResourceAmount = 3;
    let (id, handle) = w.units_mut().insert(unit, false);
    let mut expected = crate::units::notes::Notes::default();
    TimerStep::Combat(100).apply_in(&mut w, handle, true).unwrap();
    expected.step(1, 42, &[250, 100, 1, 150]);
    expected.step(2, 42, &[0, 100, 0, 0]);
    assert_eq!(TimerStep::Rotting(100).apply_in(&mut w, handle, true), Some(150));
    expected.step(5, 42, &[250, 100, 150]);
    w.units_mut().get_mut(id).unwrap().complex.mRottingAwayTime = 3950;
    TimerStep::ResourcesRotting(100).apply_in(&mut w, handle, true).unwrap();
    expected.step(6, 42, &[3950, 3, 100, 50, 2]);
    TimerStep::HealSearch(500.0).apply_in(&mut w, handle, true).unwrap();
    expected.step(3, 42, &[1.5f32.to_bits(), 500.0f32.to_bits(), 1, 1.0f32.to_bits()]);
    assert_eq!(w.shared.recording.unit_notes().commit(2), expected.commit(2));
    assert_eq!(w.shared.recording.unit_notes().reads.unrecorded, 5);
    let unit = w.units().get(id).unwrap();
    assert_eq!(unit.complex.mReloadTimer, 150);
    assert_eq!(unit.complex.mTargetSearchTimer, 0);
    assert_eq!(unit.complex.mRottingAwayTime, 50);
    assert_eq!(unit.unit.mResourceAmount, 2);
    assert_eq!(unit.complex.mHealSearchTimer, 1.0);
}

#[test]
fn timers_respect_the_store_and_skip_notes_when_inactive() {
    let mut w = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.rts.mUnitID = 17;
    unit.complex.mReloadTimer = 125;
    let (id, handle) = w.units_mut().insert(unit, false);
    w.with_unit_store_ctx(|store, _| {
        store.insert(crate::units::store::EeUnitRecord {
            id: 17,
            object: handle,
            reload_timer: 300,
            ..Default::default()
        })
    });
    TimerStep::Combat(50).apply_in(&mut w, handle, false).unwrap();
    assert_eq!(w.units().get(id).unwrap().complex.mReloadTimer, 250);
    assert_eq!(w.shared.recording.unit_notes().reads.mismatches, 1);
    assert_eq!(w.shared.recording.unit_notes().reads.unrecorded, 0);
    assert_eq!(w.shared.recording.unit_notes().commit(7), crate::units::notes::Notes::default().commit(7));
    assert_eq!(TimerStep::Combat(50).apply_in(&mut w, 0, true), None);
}

#[test]
fn combat_timers_count_down_independent_recorded_values_and_capture_in_order() {
    let mut w = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.rts.mUnitID = 21;
    unit.complex.mReloadTimer = 500;
    unit.complex.mTargetSearchTimer = 0;
    let (id, handle) = w.units_mut().insert(unit, false);
    w.with_unit_store_ctx(|store, _| {
        store.insert(crate::units::store::EeUnitRecord {
            id: 21,
            object: handle,
            reload_timer: 25,
            target_search_timer: 180,
            ..Default::default()
        })
    });
    TimerStep::Combat(50).apply_in(&mut w, handle, true).unwrap();
    let unit = w.units().get(id).unwrap();
    assert_eq!((unit.complex.mReloadTimer, unit.complex.mTargetSearchTimer), (0, 130));
    assert_eq!(w.shared.recording.unit_notes().reads.mismatches, 2);
    let mut expected = crate::units::notes::Notes::default();
    expected.step(1, 21, &[500, 50, 1, 0]);
    expected.step(2, 21, &[0, 50, 1, 130]);
    assert_eq!(w.shared.recording.unit_notes().commit(7), expected.commit(7));
}

#[test]
fn queued_goal_kinds_follow_the_first_queue_without_mutating_it() {
    let mut world = crate::World::new();
    let mut unit = crate::world::Unit::new(true);
    assert_eq!(queued_kind(&world, &unit, 0), 0);
    let a = crate::units::goal_obj::goal_new_in(&mut world, 1, false, 0);
    let b = crate::units::goal_obj::goal_new_in(&mut world, 4, false, 0);
    unit.push_owned_goal_queue(Box::new(crate::units::goals::EeUnitsGoalQueue {
        goals: vec![a, 0, b],
        ..Default::default()
    }));
    assert_eq!(queued_kind(&world, &unit, 2), 4);
    assert_eq!(queued_kind(&world, &unit, 1), 0);
    assert_eq!(queued_kind(&world, &unit, 0), 1);
    assert_eq!(queued_kind(&world, &unit, 3), 0);
    use crate::units::step::UnitStep;
    unit.unit.mHitPoints = 0;
    unit.unit.mResourceAmount = 9;
    let (id, handle) = world.units_mut().insert(Box::new(unit), true);
    assert_eq!(UnitStep::new(&mut world, handle, false).prepare_research(), None);
    assert_eq!(world.units().get(id).unwrap().unit.mResourceAmount, 9);
    world.units_mut().get_mut(id).unwrap().unit.mHitPoints = 5;
    assert_eq!(UnitStep::new(&mut world, handle, false).prepare_research(), Some(true));
    let unit = world.units().get(id).unwrap();
    assert_eq!(unit.unit.mResourceAmount, 0);
    assert_eq!(unit.owned_goal_queue(0).unwrap().goals, [a, 0, b]);
}

#[test]
fn spending_faith_keeps_the_low_word_of_signed_subtraction() {
    let mut world = crate::World::new();
    let (id, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    for (power, cost) in [(20, 5), (0, 1), (i32::MIN, 1), (i32::MAX, -1)] {
        UnitEdit::Power(power).apply_in(&mut world, handle).unwrap();
        UnitEdit::SpendFaith(cost).apply_in(&mut world, handle).unwrap();
        assert_eq!(world.units().get(id).unwrap().complex.mPower, (i64::from(power) - i64::from(cost)) as i32);
    }
}
