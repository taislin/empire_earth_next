use super::*;
use crate::combat::captured::FormulaTrace;
use std::collections::BTreeMap;

/// Records the unit changes and ordered callbacks for one update.
#[derive(Default)]
struct Mock {
    attack_frame_reads: Vec<(u64, usize)>,
    animation_models: Vec<(u64, u32)>,

    healing_reads: Vec<u64>,
    next_parts: BTreeMap<u64, u64>,
    pub assigned: Vec<(u64, u64)>,
    pub owners: Vec<(u64, u64)>,
    pub attacks: Vec<[f32; 3]>,
    playing: Option<u32>,
    audio_samples: usize,
    audio_view_checks: usize,
    audible: bool,
    queries: Vec<(u64, u64, u64)>,
    adjusted: Vec<(u64, [f32; 3])>,

    disabled: bool,
    makes: Option<u64>,
    researched: Vec<u64>,
    continued: Vec<u64>,
    produced: Vec<(u64, u64, u64)>,
    spawned: Vec<(u64, u64, [i32; 2], i32)>,
    goal: u64,
    path_dropped: bool,
    in_range: bool,
    graphic: Option<(u64, u32)>,
    created: EffectCreated,
    old_handle: EffectHandle,
    requests: Vec<EffectRequest<'static>>,

    pub frame: u32,
    pub rot_time: i32,
    pub ticks: Vec<TickCall>,
    pub foundation_reads: Vec<u64>,
    pub life: std::collections::VecDeque<bool>,
    pub life_reads: Vec<u64>,
    pub production: i32,
    pub instant: bool,
    pub number: u32,
    pub animations: Vec<(u64, u32)>,

    command: u32,
    stopped_effects: Vec<u64>,
    clock: crate::units::rec::Tick,
    started: Vec<(u64, u32)>,
    changed: Vec<u64>,
    coords: [i32; 2],
    physics: bool,
    edits: Vec<(u64, UnitEdit)>,
}

impl Mock {
    pub fn with_life(mut self, living: &[bool]) -> Self {
        self.life = living.iter().copied().collect();
        self
    }
    pub fn with_production(mut self, time: i32) -> Self {
        self.production = time;
        self
    }
    pub fn with_number(mut self, number: u32) -> Self {
        self.number = number;
        self
    }
    pub fn with_instant_build(mut self) -> Self {
        self.instant = true;
        self
    }

    fn with_command(mut self, command: u32) -> Self {
        self.command = command;
        self
    }
    pub fn with_ms(mut self, ms: i32) -> Self {
        self.clock.ms = ms;
        self
    }
    fn with_count(mut self, count: u32) -> Self {
        self.clock.number = count;
        self
    }
    fn with_coords(mut self, x: i32, y: i32) -> Self {
        self.coords = [x, y];
        self
    }
}

impl UcHost for Mock {
    fn animation_input(
        &mut self,
        _: u64,
        _: u64,
    ) -> (Option<crate::units::animate::EeUnitsAnimateIn>, std::sync::Arc<ee_base::random::RandomStream>) {
        (None, Default::default())
    }
    fn animation_clock(&mut self, _: u64, unit: u64, input: &mut crate::units::animate::EeUnitsAnimateIn) {
        input.tick_ms = self.tick_ms() as u32;
        input.time = 0;
        input.frame = self.animation_frame(unit);
    }
    fn regeneration_input(
        &mut self,
        unit: u64,
        garrison: bool,
    ) -> Option<(crate::combat::EeCombatRegenerateIn, FormulaTrace)> {
        assert!(garrison);
        self.healing_reads.push(unit);
        None
    }
    fn next_part(&mut self, u: u64) -> u64 {
        self.next_parts.get(&u).copied().unwrap_or_default()
    }
    fn death_spawn(&mut self, class: u64, unit: u64) -> Option<DeathSpawn> {
        assert_eq!(class, 100);
        Some(DeathSpawn {
            class: 40,
            position: self.physical_position(unit),
            tile: self.tile_coords(unit),
            owner: self.spawn_owner(unit),
        })
    }
    fn muzzle_flash(&mut self, unit: u64) -> Option<(Provider, u64)> {
        assert_eq!(unit, 9);
        Some((Provider::default(), 3))
    }
    fn set_projectile_owner(&mut self, shot: u64, owner: u64) {
        self.owners.push((shot, owner));
    }
    fn assign_unit_goal(&mut self, unit: u64, goal: u64) {
        self.assigned.push((unit, goal));
    }
    fn ground_attack(&mut self, location: [f32; 3]) -> u64 {
        self.attacks.push(location);
        77
    }

    fn unit_audio(&self, _: u64) -> crate::units::audio::UnitAudio {
        Default::default()
    }
    fn playing_sample(&mut self, _: &crate::units::audio::UnitAudio) -> u32 {
        self.audio_samples += 1;
        self.playing.unwrap()
    }
    fn sound_in_view(&mut self, _: u64) -> bool {
        self.audio_view_checks += 1;
        self.audible
    }
    fn model_sounds(&self, _: u64, _: Option<usize>) -> [u64; 2] {
        [70, 80]
    }
    fn sample_id(&self, _: &crate::units::audio::Sounds, sound: u64) -> u32 {
        if sound == 80 {
            9
        } else {
            7
        }
    }
    fn sound_parameters(&mut self, UnitSound { class, unit, sound }: UnitSound) -> [f32; 3] {
        self.queries.push((class, unit, sound));
        [0.5, 0., 0.]
    }
    fn adjust_sound(&mut self, unit: u64, params: [f32; 3]) {
        self.adjusted.push((unit, params));
    }

    fn building_disabled(&mut self, unit: u64) -> bool {
        assert_eq!(unit, 1);
        self.disabled
    }
    fn complete_research(&mut self, unit: u64) -> Option<u64> {
        self.researched.push(unit);
        self.makes
    }
    fn continue_production(&mut self, unit: u64) {
        self.continued.push(unit);
    }
    fn finish_production(&mut self, class: u64, unit: u64, made: u64) -> bool {
        self.produced.push((class, unit, made));
        false
    }
    fn is_land_building(&mut self, _: u64) -> bool {
        false
    }
    fn spawn_owner(&mut self, unit: u64) -> Option<u32> {
        assert_eq!(unit, 1);
        Some(3)
    }
    fn spawn_on_tile(&mut self, class: u64, creator: Option<u64>, tile: [i32; 2], player: i32) -> u64 {
        self.spawned.push((class, creator.unwrap_or_default(), tile, player));
        8
    }
    fn complex_handle(&mut self, unit: u64) -> u64 {
        assert_eq!(unit, 8);
        9
    }
    fn current_goal(&mut self, unit: u64) -> u64 {
        assert_eq!(unit, 1);
        assert!(!self.path_dropped);
        self.goal
    }
    fn goal_type(&mut self, goal: u64) -> u8 {
        assert_eq!(goal, 7);
        crate::unit_ids::EEUnitGoalKind::kGoalHealUnit as u8
    }
    fn drop_unit_path(&mut self, unit: u64) {
        assert_eq!(unit, 1);
        self.path_dropped = true;
    }
    fn heal_target(&self, goal: u64) -> u64 {
        assert_eq!(goal, 7);
        if self.animations.is_empty() {
            9
        } else {
            10
        }
    }
    fn can_reach_patient(&self, unit: u64, target: u64) -> bool {
        assert!(self.path_dropped);
        assert_eq!((unit, target), (1, 9));
        self.in_range
    }
    fn healing_graphic(&self, _: u64) -> Option<(Provider, u64, u32)> {
        self.graphic.map(|(handle, kind)| (Provider::default(), handle, kind))
    }
    fn create_effect_at(&mut self, _: Provider, request: EffectRequest<'static>) -> EffectCreated {
        self.requests.push(request);
        self.created
    }
    fn active_heal_effect(&self, _: u64) -> EffectHandle {
        self.old_handle
    }

    fn cinematic(&self) -> bool {
        false
    }
    fn attack_animation(&mut self, unit: u64) -> crate::units::animate::EeUnitsAnimateIn {
        self.attack_frame_reads.push((unit, self.animation_models.len()));
        let mut frames = crate::units::animate::EeUnitsAnimateIn { state: 3, ..Default::default() };
        self.animation_model(unit, &mut frames);
        frames
    }
    fn animation_model(&mut self, unit: u64, model: &mut crate::units::animate::EeUnitsAnimateIn) {
        self.animation_models.push((unit, model.state));
    }
    fn animation_state(&mut self, _: u64) -> u32 {
        0
    }
    fn animation_paused(&mut self, _: u64) -> bool {
        false
    }
    fn animation_frame(&mut self, _: u64) -> u32 {
        self.frame
    }
    fn foundation(&mut self, unit: u64) -> bool {
        self.foundation_reads.push(unit);
        false
    }
    fn step_physics(&mut self, class: u64, unit: u64) {
        self.ticks.push(TickCall::Physics(class, unit));
    }
    fn advance_orbitals(&mut self, unit: u64) {
        self.ticks.push(TickCall::Orbitals(unit));
    }
    fn advance_camouflage(&mut self, class: u64, unit: u64) {
        self.ticks.push(TickCall::Camouflage(class, unit));
    }
    fn advance_effects(&mut self, class: u64, unit: u64) {
        self.ticks.push(TickCall::Effects(class, unit));
    }
    fn advance_rot(&mut self, unit: u64) -> i32 {
        self.ticks.push(TickCall::Rot(unit));
        self.rot_time
    }
    fn decay_resources(&mut self, unit: u64) {
        self.ticks.push(TickCall::Resources(unit));
    }
    fn advance_combat_timers(&mut self, unit: u64) {
        self.ticks.push(TickCall::CombatTimers(unit));
    }
    fn living(&mut self, unit: u64) -> bool {
        self.life_reads.push(unit);
        self.life.pop_front().unwrap_or(false)
    }
    fn sound_schedule(&self, unit: u64) -> Option<(u32, u32, crate::units::audio::UnitAudio)> {
        self.playing.map(|_| (self.clock.number, self.number, self.unit_audio(unit)))
    }
    fn instant_build(&self, _unit: u64) -> bool {
        self.instant
    }
    fn production_time(&self, _unit: u64) -> i32 {
        self.production
    }
    fn play_animation(&mut self, unit: u64, animation: u32) {
        self.animations.push((unit, animation));
    }

    fn unit_command(&mut self, _: u64) -> u32 {
        self.command
    }
    fn stop_unit_effect(&mut self, unit: u64) {
        self.stopped_effects.push(unit)
    }
    fn tick_ms(&mut self) -> i32 {
        self.clock.ms
    }
    fn start_unit_action(&mut self, u: u64, a: u32) {
        self.started.push((u, a))
    }
    fn unit_action_changed(&mut self, u: u64) {
        self.changed.push(u)
    }

    fn physical_position(&mut self, unit: u64) -> [f32; 3] {
        assert_eq!(unit, 1);
        [1., 2., -1.]
    }
    fn tile_coords(&mut self, _unit: u64) -> [i32; 2] {
        self.coords
    }
    fn class_profile(&mut self, _: u64) -> crate::units::uc_create::ClassProfile {
        crate::units::uc_create::ClassProfile { physics: self.physics, ..Default::default() }
    }
    fn edit_unit(&mut self, unit: u64, edit: UnitEdit) {
        self.edits.push((unit, edit));
    }
}

#[test]
fn heal_needs_a_goal_in_range() {
    for goal in [0, 7] {
        let mut h = Mock { goal, ..Default::default() };
        heal(&mut h, 100, 1);
        assert!(h.path_dropped);
        assert!(h.animations.is_empty() && h.requests.is_empty());
    }
}

#[test]
fn heal_draws_its_effect_by_kind_and_keeps_the_handle() {
    let base = |kind| Mock {
        goal: 7,
        in_range: true,
        graphic: Some((30, kind)),
        created: EffectCreated { result: 0, handle: EffectHandle(55) },
        ..Default::default()
    };
    let mut h = base(0x21);
    heal(&mut h, 100, 1);
    assert_eq!(
        h.requests,
        [EffectRequest { graphic_effect: 30, place: EffectPlace::BetweenUnits { from: 1, to: 10 } }]
    );
    assert_eq!(h.edits, [(1, UnitEdit::HealEffect(55))]);
    assert_eq!(h.animations, [(1, 3)]);
    let mut h = base(0x2c);
    h.old_handle = EffectHandle(55);
    heal(&mut h, 100, 1);
    assert_eq!(
        h.requests,
        [EffectRequest {
            graphic_effect: 30,
            place: EffectPlace::Unit { unit: 10, keeps_unit: false, tag_point: 0, goal_index: 0 }
        }]
    );
    assert!(h.edits.is_empty(), "the same handle is not stored again");
    let mut h = base(0x14);
    h.created.result = 1;
    heal(&mut h, 100, 1);
    assert_eq!(h.requests.len(), 1);
    assert!(h.edits.is_empty(), "a failed creation keeps the old handle");
    let mut h = base(0x11);
    h.old_handle = EffectHandle(99);
    heal(&mut h, 100, 1);
    assert!(h.requests.is_empty());
    assert_eq!(h.edits, [(1, UnitEdit::HealEffect(0))]);
}

#[test]
fn building_production_counts_down_and_produces() {
    let mut h = Mock::default().with_production(30).with_life(&[true]).with_ms(50);
    h.makes = Some(40);
    update_building(&mut h, 100, 1);
    assert_eq!(h.produced, [(100, 1, 40)]);
    assert!(h.edits.contains(&(1, UnitEdit::ProductionTime(5000))), "a failed production waits 5 s");
    // the garrison's healing (uc_anim.rs) reads the healing points first: none here
    assert_eq!(h.healing_reads, [1]);
    // a technology is researched at once; a disabled living building does nothing
    let mut h = Mock::default().with_production(30).with_life(&[true]).with_instant_build();
    update_building(&mut h, 100, 1);
    assert_eq!(h.researched, [1]);
    assert_eq!(h.stopped_effects, [1]);
    assert_eq!(h.continued, [1]);
    assert!(h.edits.contains(&(1, UnitEdit::ProductionTime(0))));
    let mut h = Mock::default().with_life(&[true]);
    h.disabled = true;
    update_building(&mut h, 100, 1);
    assert!(h.continued.is_empty());
    assert!(h.ticks.is_empty());
    assert!(h.edits.is_empty() && h.healing_reads.is_empty());
    assert_eq!(h.life_reads, [1]);
}

#[test]
fn a_rotting_building_rots_its_parts() {
    let mut h = Mock::default().with_command(6002);
    h.rot_time = 900;
    h.next_parts.extend([(1, 2), (2, 3)]);
    update_building(&mut h, 100, 1);
    assert_eq!(h.edits, [(2, UnitEdit::RottingTime(900)), (3, UnitEdit::RottingTime(900))]);
}

#[test]
fn an_animal_fires_on_its_attack_frames() {
    let mut h = Mock::default().with_command(2021).with_coords(-10000, 0);
    h.frame = 12;
    h.physics = true;
    update_animal(&mut h, 100, 1);
    // The animation clock sees its model before the attack set is chosen and read.
    assert_eq!(h.attack_frame_reads, [(1, 1)]);
    assert_eq!(h.animation_models, [(1, 0), (1, 3)]);
    assert_eq!(h.ticks, [TickCall::Effects(100, 1), TickCall::CombatTimers(1)], "off-map animal skips physics");
}

#[test]
fn the_sound_is_refreshed_on_its_ticks() {
    let base = || Mock { playing: Some(9), ..Default::default() }.with_count(21).with_number(42);
    let mut h = base();
    refresh_sound(&mut h, 100, 1);
    assert_eq!(h.audio_view_checks, 0, "42 and 21 agree mod 21");
    assert_eq!(h.queries, [(100, 1, 80)]);
    assert_eq!(h.adjusted, [(1, [0.5, 0., 0.])]);
    let mut h = base().with_count(22);
    refresh_sound(&mut h, 100, 1);
    assert_eq!((h.audio_view_checks, h.audio_samples), (0, 0), "not this unit's tick");
    let mut h = base().with_count(24);
    refresh_sound(&mut h, 100, 1);
    assert_eq!((h.audio_view_checks, h.audio_samples), (1, 0), "offscreen");
    h.audible = true;
    h.playing = Some(7);
    refresh_sound(&mut h, 100, 1);
    assert_eq!(h.queries, [(100, 1, 70)]);
    h.playing = None;
    refresh_sound(&mut h, 100, 1);
    assert_eq!(h.audio_view_checks, 2, "inactive voices skip the camera test");
}

#[test]
fn the_death_unit_is_launched_from_the_ground() {
    let mut h = Mock::default().with_coords(5, 6);
    create_death_unit(&mut h, 100, 1);
    assert_eq!(h.spawned, [(40, 0, [5, 6], 3)]);
    assert_eq!(h.assigned, [(9, 77)]);
    assert_eq!(h.owners, [(9, 1)]);
    assert_eq!(h.started, [(9, 10003)]);
    assert_eq!(h.changed, [9]);
    assert_eq!(h.attacks, [[1., 2., 0.3]], "a point under the ground is raised");
    assert_eq!(h.requests.len(), 1);
    assert_eq!(h.requests[0].graphic_effect, 3);
    let EffectPlace::Placed { at } = &h.requests[0].place else { panic!() };
    assert_eq!([at.x, at.y, at.z], h.attacks[0]);
    assert!(h.edits.contains(&(9, UnitEdit::ProjectileStart([1., 2., 0.3]))));
}

#[test]
fn edits_resolve_the_live_class_and_stats_each_time() {
    use crate::ids::{BehaviorId, ClassId, StatsHandle};
    use crate::world::{Unit, UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let class = ClassId::new(1);
    let mut base = UnitClass::new();
    base.fields.mAmmunition = 8;
    base.fields.mHealDelay = 2.5;
    base.links.mBehavior = Some(BehaviorId::new(3));
    let class_handle = world.unit_classes_mut().insert(class, base);
    let mut stats = UnitClassUpgrade::new(Some(class));
    stats.fields.mMaxHitPoints = 50;
    let stats = world.register_upgrade(stats);
    let mut unit = Box::new(Unit::new(true));
    unit.unit.mStats = StatsHandle::from_u64(stats);
    unit.unit.mUnitClass = Some(class);
    let (id, handle) = world.units_mut().insert(unit, false);
    for change in
        [UnitEdit::HealDelayFrom(class_handle), UnitEdit::RememberMaxHitPoints, UnitEdit::LoadoutFrom(class_handle)]
    {
        change.apply_in(&mut world, handle).unwrap();
    }
    let fields = &world.units().get(id).unwrap().complex;
    assert_eq!((fields.mHealSearchTimer, fields.mLastHitPoints, fields.mAmmunition), (2.5, 50, 8));
    assert_eq!(fields.mBehavior, Some(BehaviorId::new(3)));
    world.unit_classes_mut().get_mut(class).unwrap().links.mBehavior = None;
    UnitEdit::RestoreBehavior.apply_in(&mut world, handle).unwrap();
    assert!(world.units().get(id).unwrap().complex.mBehavior.is_none());
    world.remove_upgrade(stats).unwrap();
    assert_eq!(UnitEdit::RememberMaxHitPoints.apply_in(&mut world, handle), None);
    world.units_mut().remove(id).unwrap();
    assert_eq!(UnitEdit::RememberHitPoints.apply_in(&mut world, handle), None);
}

#[test]
fn a_gate_edit_sets_both_fields_and_height_preserves_negative_zero() {
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mHeight = -0.0;
    let (id, handle) = world.units_mut().insert(unit, false);
    world.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(id);
    crate::units::ucb_gate::WallFacing::Highlight(3)
        .apply(crate::units::step::UnitStep::new(&mut world, handle, false))
        .unwrap();
    UnitEdit::Height(0.0).apply_in(&mut world, handle).unwrap();
    let fields = &world.units().get(id).unwrap().complex;
    assert!(fields.mIsTinted);
    assert_eq!(fields.mGateDirection, 3);
    assert_eq!(fields.mHeight.to_bits(), (-0.0f32).to_bits());
    UnitEdit::FlightHeight(0.0).apply_in(&mut world, handle).unwrap();
    assert_eq!(world.units().get(id).unwrap().complex.mHeight.to_bits(), 0f32.to_bits());
}

#[test]
fn class_edits_use_the_supplied_world_and_leave_unassigned_amounts_alone() {
    let mut world = crate::World::new();
    let class = crate::ids::ClassId::new(1);
    let mut base = crate::world::UnitClass::new();
    base.fields.mResourceAmount = 47;
    base.fields.mCruiseAltitude = 4.0;
    base.fields.mMissileDelayTime = 123;
    let source = world.unit_classes_mut().insert(class, base);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.unit.mResourceAmount = 18;
    unit.complex.mLauncherClass = Some(class);
    let (id, handle) = world.units_mut().insert(unit, false);
    UnitEdit::ResourceFrom(source).apply_in(&mut world, handle).unwrap();
    assert_eq!(world.units().get(id).unwrap().unit.mResourceAmount, 18);
    world.unit_classes_mut().get_mut(class).unwrap().fields.mResourceType = 2;
    for edit in [UnitEdit::ResourceFrom(source), UnitEdit::RaiseToCruise(source), UnitEdit::LaunchTimers] {
        edit.apply_in(&mut world, handle).unwrap();
    }
    EditTarget::Direct(handle).edit(&mut world, UnitEdit::LaunchYaw(-0.0)).unwrap();
    let u = world.units().get(id).unwrap();
    assert_eq!(u.complex.mLaunchYaw.to_bits(), (-0.0_f32).to_bits());
    assert_eq!((u.unit.mResourceType, u.unit.mResourceAmount), (2, 47));
    assert_eq!((u.complex.mHeight, u.complex.mFlightTime, u.complex.mCloaked), (4.0, 123, 300_000));
    world.units_mut().get_mut(id).unwrap().complex.mHeight = 7.0;
    UnitEdit::RaiseToCruise(source).apply_in(&mut world, handle).unwrap();
    assert_eq!(world.units().get(id).unwrap().complex.mHeight, 7.0);
}

#[test]
fn frame_and_contact_edits_keep_equal_signed_zeros() {
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mAnimationFraction = -0.0;
    unit.complex.mInitialContactLocation.x = -0.0;
    unit.complex.mInitialContactHeading = 1.25;
    let (id, handle) = world.units_mut().insert(unit, false);
    UnitEdit::AnimationFrame { next: 4, fraction: 0.0 }.apply_in(&mut world, handle).unwrap();
    UnitEdit::StartContact([0.0; 3]).apply_in(&mut world, handle).unwrap();
    let c = &world.units().get(id).unwrap().complex;
    assert_eq!(c.mNextFrame, 4);
    assert_eq!(c.mAnimationFraction.to_bits(), (-0.0f32).to_bits());
    assert_eq!(c.mInitialContactLocation.x.to_bits(), (-0.0f32).to_bits());
    assert_eq!(c.mInitialContactHeading, 0.0);
}

#[test]
fn tick_snapshot_filters_only_living_disabled_or_stationary_foundations() {
    let mut u = crate::world::Unit::new(true);
    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    u.rts.mTileX = -10000;
    u.unit.mHitPoints = 10;
    u.physical_model.frame = 4;
    u.complex.mIsFoundation = true;
    u.complex.mCurrentPhysicsAction = 0;
    let standing = UnitTick::read(&u);
    u.complex.mCurrentPhysicsAction = 2;
    u.physical_model.frame = 5;
    assert!(standing.skip_armed());
    assert_eq!(standing.frame, 4);
    assert!(!standing.on_map);
    assert!(!UnitTick::read(&u).skip_armed());
    u.complex.mIsDisabled = true;
    assert!(UnitTick::read(&u).skip_armed());
    u.unit.mHitPoints = 0;
    assert!(!UnitTick::read(&u).skip_armed());
}

#[test]
fn animal_and_priest_tick_retains_frame_and_health_before_physics() {
    let mut u = crate::world::Unit::new(true);
    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    u.rts.mTileX = 9;
    u.physical_model.frame = 6;
    u.unit.mHitPoints = 80;
    u.complex.mLastHitPoints = 90;
    let start = UnitTick::read_and_remember(&mut u);
    u.physical_model.frame = 7;
    u.unit.mHitPoints = 75;
    u.rts.mTileX = -10000;
    assert_eq!(start.frame, 6);
    assert!(start.on_map);
    assert_eq!(u.complex.mLastHitPoints, 80);
    assert!(!UnitTick::read_and_remember(&mut u).on_map);
    assert_eq!(u.complex.mLastHitPoints, 75);
}

#[test]
fn remembered_physics_uses_the_dispatch_class_and_requires_a_live_tile() {
    use crate::units::step::UnitStep;
    use crate::world::unit_class_fields::PhysicsModelHandle;
    let mut w = crate::World::new();
    let mut class = crate::world::UnitClass::new();
    class.links.mPhysicsModel = PhysicsModelHandle::from_raw(crate::units::pm::ee_units_pm_model(1) as usize);
    let active = class.as_handle();
    w.unit_classes_mut().insert(crate::ids::ClassId::new(1), class);
    let passive = crate::ids::ClassId::new(2);
    w.unit_classes_mut().insert(passive, crate::world::UnitClass::new());
    let mut u = Box::new(crate::world::Unit::new(true));
    u.unit.mUnitClass = Some(passive);
    u.rts.mTileX = 0;
    u.physical_model.frame = 6;
    u.unit.mHitPoints = 80;
    let (id, handle) = w.units_mut().insert(u, true);
    assert_eq!(UnitStep::new(&mut w, handle, false).remember_frame(active), Some((6, true)));
    let u = w.units_mut().get_mut(id).unwrap();
    assert_eq!(u.complex.mLastHitPoints, 80);
    u.rts.mTileX = -10000;
    u.unit.mHitPoints = 70;
    assert_eq!(UnitStep::new(&mut w, handle, false).remember_frame(active), Some((6, false)));
    assert_eq!(w.units().get(id).unwrap().complex.mLastHitPoints, 70);
    w.units_mut().remove(id);
    assert_eq!(UnitStep::new(&mut w, handle, false).remember_frame(active), None);
}

#[test]
fn production_samples_the_owners_instant_build_before_callbacks() {
    let mut w = crate::World::new();
    let pid = crate::ids::PlayerId::new(2).unwrap();
    let mut player = Box::new(crate::world::Player::new());
    player.fields.mInstantBuild = true;
    w.set_player(pid, player);
    let mut u = crate::world::Unit::new(true);
    u.unit.mHitPoints = 5;
    u.complex.mProductionTime = 23;
    u.rts.mPlayer = Some(pid);
    assert_eq!(ProductionTick::read(&w, &u), ProductionTick::Advance { time: 23, tick: 0, instant: true });
    u.complex.mIsDisabled = true;
    assert_eq!(ProductionTick::read(&w, &u), ProductionTick::Disabled);
    u.unit.mHitPoints = 0;
    assert_eq!(ProductionTick::read(&w, &u), ProductionTick::Idle);
}

#[test]
fn editor_edits_resolve_the_parent_and_part_in_the_supplied_session() {
    let editor_id = 0xe500_0023;
    let session = |effect| {
        let mut world = crate::World::new();
        let mut linked = Box::new(crate::world::Unit::new(true));
        linked.complex.mFireEffect.mValue = effect;
        let (part, _) = world.units_mut().insert(linked, false);
        let mut parent = Box::new(crate::world::Unit::new(false));
        parent.unit.mComplexUnit = Some(part);
        let (_, handle) = world.units_mut().insert(parent, false);
        world.unit_ids.register(editor_id, handle as usize);
        (world, part)
    };
    let (old, old_part) = session(7);
    let (mut live, live_part) = session(11);
    EditTarget::EditorUnit(editor_id).edit(&mut live, UnitEdit::FireEffect(21)).unwrap();
    assert_eq!(live.units().get(live_part).unwrap().complex.mFireEffect.mValue, 21);
    assert_eq!(old.units().get(old_part).unwrap().complex.mFireEffect.mValue, 7);
}

#[test]
fn goal_edits_keep_optional_slots_and_signed_counter_wraps() {
    let mut world = crate::World::new();
    let (id, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    let record = world.units_mut().get_mut(id).unwrap();
    record.unit.mResourceAmount = 7;
    record.complex.mNumBuilders = i32::MAX;
    for edit in [
        UnitEdit::Formation { slot: Some(12), rank: 3 },
        UnitEdit::Formation { slot: None, rank: -1 },
        UnitEdit::BuilderDelta(1),
        UnitEdit::EmptyLoad(91),
        UnitEdit::SpecialAttack(true),
        UnitEdit::SearchTimer(-1),
    ] {
        EditTarget::Direct(unit).edit(&mut world, edit).unwrap();
    }
    let record = world.units().get(id).unwrap();
    assert_eq!((record.complex.mFormationSlot, record.complex.mFormationRank), (12, -1));
    assert_eq!(record.complex.mNumBuilders, i32::MIN);
    assert_eq!((record.unit.mResourceType, record.unit.mResourceAmount), (91, 0));
    assert!(record.complex.mIsSpecialAttack);
    assert_eq!(record.complex.mTargetSearchTimer, -1);
}

#[test]
fn refueling_keeps_flight_stats_independent_of_the_dispatch_class() {
    use crate::ids::{ClassId, StatsHandle};
    use crate::world::{Unit, UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let mut airframe = UnitClass::new();
    airframe.fields.mAmmunition = 12;
    let class = world.unit_classes_mut().insert(ClassId::new(4), airframe);
    let mut upgrade = UnitClassUpgrade::new(Some(ClassId::new(2)));
    upgrade.fields.mFlightTime = 80;
    let stats = world.register_upgrade(upgrade);
    let mut unit = Box::new(Unit::new(true));
    unit.complex.mFlightTime = 7;
    let (id, handle) = world.units_mut().insert(unit, false);
    UnitEdit::Refuel(class).apply_in(&mut world, handle).unwrap();
    let unit = world.units_mut().get_mut(id).unwrap();
    assert_eq!((unit.complex.mFlightTime, unit.complex.mAmmunition), (7, 12));
    unit.unit.mStats = StatsHandle::from_u64(stats);
    unit.complex.mAmmunition = 3;
    world.unit_classes_mut().by_handle_mut(class).unwrap().fields.mIsParatrooperBomber = true;
    UnitEdit::Refuel(class).apply_in(&mut world, handle).unwrap();
    let unit = world.units().get(id).unwrap();
    assert_eq!((unit.complex.mFlightTime, unit.complex.mAmmunition), (80, 3));
    world.upgrade_mut(stats).unwrap().fields.mFlightTime = -1;
    UnitEdit::Refuel(0).apply_in(&mut world, handle).unwrap();
    let unit = world.units().get(id).unwrap();
    assert_eq!((unit.complex.mFlightTime, unit.complex.mAmmunition), (-1, 3));
}
