use super::*;
use crate::units::uc_mock::Mock;

#[test]
fn a_paused_unit_only_counts_its_hold() {
    // a paused, non-looping state: the clock asks nothing more than the reads; no sound
    let mut h = Mock::default().with_ms(100);
    h.animation_paused = true;
    let steps = animate(&mut h, 1, 2);
    assert_eq!(steps, 0);
    assert!(h.foundation_reads.is_empty());
    assert!(h.velocity_reads.is_empty());
    assert!(!h.edits.iter().any(|e| matches!(e.2, UnitEdit::AnimationFrame { .. })));
}

#[test]
fn a_running_unit_steps_its_frames_and_sets_the_next() {
    let mut h = Mock::default().with_ms(100);
    h.animation_models.insert(
        0,
        EeUnitsAnimateIn { frame_time: 50, frame_count: 10, last_frame: 9, loops: true, ..Default::default() },
    );
    animate(&mut h, 1, 2);
    assert_eq!(h.model_reads, [(2, 0)]);
    assert!(h.edits.iter().any(|e| matches!(e.2, UnitEdit::AnimationFrame { .. })));
    assert!(h.foundation_reads.is_empty());
}

#[test]
fn a_shot_fires_when_the_frame_crosses_the_sound_frame() {
    for (animation, paused, steps, fires) in
        [(3, false, 1, true), (3, true, 1, false), (3, false, 0, false), (1, false, 1, false)]
    {
        let mut h =
            Mock { attack_frame: 3, animation_state: animation, animation_paused: paused, ..Default::default() }
                .with_frame(4);
        h.animation_models.insert(3, EeUnitsAnimateIn { sound1_frame: 5, sound2_frame: 50, ..Default::default() });
        fire_on_attack_frame(&mut h, 1, 2, steps, 6);
        assert_eq!(h.model_reads, [(2, 3)]);
        assert_eq!(h.fired_shots, if fires { vec![(1, 2)] } else { vec![] });
    }
}

#[test]
fn turrets_without_a_combat_goal_turn_back_and_only_changed_angles_are_stored() {
    let mut h = Mock { turret_angles: vec![0., 1.5, -0.25], turret_rate: 10., ..Default::default() }
        .with_life(&[true])
        .with_seconds(0.1);
    turn_turrets(&mut h, 1, 2);
    assert!(h.goal_queries.is_empty());
    assert_eq!(h.turret_models, [2]);
    assert_eq!(h.turret_reads, [0, 1, 2]);
    assert_eq!(
        h.edits.iter().map(|&(_, unit, edit)| (unit, edit)).collect::<Vec<_>>(),
        [(2, UnitEdit::TurretAngle(1, 0.5)), (2, UnitEdit::TurretAngle(2, 0.))]
    );
}

#[test]
fn a_dead_unit_does_not_turn_its_turrets_back() {
    let mut h = Mock { turret_angles: vec![1., 2.], ..Default::default() };
    turn_turrets_back(&mut h, 1, 2);
    assert!(h.turret_models.is_empty());
    assert!(h.edits.is_empty());
}

#[test]
fn turrets_aim_at_a_simple_target_tile() {
    let mut h = Mock::default().with_goal(5).with_goal_kind(GOAL_ATTACK_UNIT).with_target(9).with_coords(3, 0);
    turn_turrets(&mut h, 1, 2);
    assert!(h.coord_reads == [9]);
    assert!(h.physical_reads.is_empty());
}

#[test]
fn the_trail_timer_counts_down_then_fires() {
    let mut h = Mock::default().with_ms(100);
    h.trail = 30;
    update_trail(&mut h, 1, 2);
    assert!(h.edited(2, UnitEdit::TrailTimer(0)));
    assert!(h.trail_emissions.is_empty());
    let mut h = Mock { trail_duration: 75, ..Default::default() };
    update_trail(&mut h, 1, 2);
    assert_eq!(h.trail_emissions, [(1, 2, 0)]);
    assert!(h.edited(2, UnitEdit::TrailTimer(75)));
}

#[test]
fn ripples_wait_on_land_and_count_on_water() {
    let mut h = Mock::default().on_tile(4);
    update_ripples(&mut h, 1, 2);
    assert!(h.wake_reads.is_empty());
    let mut h = Mock::default().on_tile(4).with_ms(100);
    h.terrain = TERRAIN_DEEP_WATER;
    h.ripple_interval = [100, 1000];
    update_ripples(&mut h, 1, 2);
    assert!(h.edited(2, UnitEdit::WakeTimer(100)));
    let mut h = Mock::default().on_tile(4).with_velocity(2.);
    h.terrain = TERRAIN_SHALLOW_WATER;
    h.ripple_interval = [100, 1000];
    h.group_inverse = Some(0.25);
    h.wake = 550;
    update_ripples(&mut h, 1, 2);
    assert_eq!(h.ripple_sources, [2]);
    assert!(h.edited(2, UnitEdit::WakeTimer(0)));
}

#[test]
fn ripples_appear_only_under_water() {
    let mut h = Mock::default().visible().with_tile(8).at_height(-1.0);
    h.ripple_points = vec![[1., 2., -0.5], [3., 4., 0.], [5., 6., -0.25]];
    create_ripples(&mut h, 1, 2);
    assert_eq!(h.tile_queries, [[1, 2], [3, 4], [5, 6]]);
    assert_eq!(h.ripple_emissions, [(1, [1., 2., -0.5]), (1, [5., 6., -0.25])]);
    let mut h = Mock { ripple_points: vec![[1., 2., -0.5]], ..Default::default() };
    create_ripples(&mut h, 1, 2);
    assert!(h.transform_reads.is_empty());
}

#[test]
fn a_garrison_heals_each_due_tick_and_refreshes_the_panel() {
    let mut h = Mock::default().with_passengers(3);
    h.garrison = vec![Some(12), None, Some(14)];
    h.selected_unit = Some(2);
    h.regeneration =
        crate::combat::EeCombatRegenerateIn { tick_ms: 1, interval: 3, hit_points: 10, ..Default::default() };
    h.healing = crate::combat::EeCombatHealIn { hit_points: 2, healing: 5, max_hit_points: 10 };
    heal_garrison(&mut h, 1, 2);
    assert_eq!(h.health_changes, [(12, 7), (14, 7)]);
    assert_eq!(h.panel_resets, 1);
    assert!(h.edited(2, UnitEdit::RegenerationTimer(3)));
}

#[test]
fn no_garrison_healing_in_a_cinematic() {
    let mut h = Mock::default().with_passengers(2).during_cinematic();
    h.healing.healing = 5;
    heal_garrison(&mut h, 1, 2);
    assert!(h.regeneration_reads.is_empty());
}

#[test]
fn regeneration_sets_the_hit_points_and_the_timer() {
    let mut h = Mock {
        regeneration: crate::combat::EeCombatRegenerateIn {
            timer: 0,
            tick_ms: 1,
            interval: 4,
            hit_points: 5,
            regeneration: 4,
            max_hit_points: 10,
        },
        ..Default::default()
    };
    regenerate(&mut h, 1, 2);
    assert_eq!(h.health_changes, [(2, 9)]);
    assert_eq!(h.panel_resets, 0);
    assert!(h.edited(2, UnitEdit::RegenerationTimer(4)));
}

#[test]
fn a_placed_unit_joins_the_region_of_its_tile() {
    let mut h = Mock::default().placed().with_coords(17, 9).with_complex(55);
    h.regions = crate::combat::regions::EeCombatUnitRegions::new(3, 8);
    region(&mut h, 1, 2, true);
    assert_eq!(h.regions.region(2, 1).unwrap(), &[55]);
    region(&mut h, 1, 2, false);
    assert!(h.regions.region(2, 1).unwrap().is_empty());
    h.path_marker = true;
    region(&mut h, 1, 2, true);
    assert!(h.regions.region(2, 1).unwrap().is_empty());
}

#[test]
fn animation_snapshot_matches_statement_inputs_and_survives_unit_changes() {
    use crate::ids::{ClassId, StatsHandle};
    use crate::world::unit_class_fields::GraphicObjectHandle;
    use crate::world::{Unit, UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let id = ClassId::new(2);
    let mut base = UnitClass::new();
    base.fields.mMaxVelocity = 6.0;
    base.fields.mMaxAngularVelocity = 3.0;
    let class = world.unit_classes_mut().insert(id, base);
    let mut stats = UnitClassUpgrade::new(Some(id));
    stats.fields.mCanFireOverWalls = true;
    stats.links.mModel = GraphicObjectHandle::from_raw(47);
    let stats = world.register_upgrade(stats);
    let mut u = Unit::new(true);
    u.unit.mStats = StatsHandle::from_u64(stats);
    u.complex.mAnimation = 8;
    u.complex.mAnimationTime = 17;
    u.complex.mVelocity = 4.5;
    u.complex.mAngularVelocity.yaw = -2.0;
    u.physical_model.frame = 7;
    let mut g = ee_data::tables::graphic_object_default();
    g.mIsSpeedScaled[8] = true;
    g.mLoops[8] = true;
    g.mSharesFrames[8] = true;
    g.mHoldTimes[8] = 150;
    g.mStartFrames[8] = 6;
    g.mLastFrames[8] = 11;
    g.mFrameCounts[8] = 6;
    g.mFrameTimes[8] = 50;
    g.mSound1Frames[8] = 8;
    g.mSound2Frames[8] = 10;
    for paused in [false, true] {
        u.complex.mIsAnimationPaused = paused;
        let snapshot = AnimationSnapshot::read(&world, Some(&u), class, Some(100));
        assert_eq!(snapshot.model, Some(47));
        u.complex.mIsAnimationPaused = !paused;
        let mut h = Mock::default().with_ms(100).with_frame(7).with_velocity(4.5);
        h.animation_state = 8;
        h.animation_time = 17;
        h.animation_paused = paused;
        h.fires_over_walls = true;
        h.animation_speeds = (6.0, -2.0, 3.0);
        h.animation_models.insert(
            8,
            EeUnitsAnimateIn {
                loops: true,
                speed_scaled: true,
                shares_frames: true,
                hold_time: 150,
                start_frame: 6,
                last_frame: 11,
                frame_count: 6,
                frame_time: 50,
                sound1_frame: 8,
                sound2_frame: 10,
                ..Default::default()
            },
        );
        assert_eq!(snapshot.input(&g), animation_fields(&mut h, class, 1));
    }
    u.complex.mIsFoundation = true;
    assert!(AnimationSnapshot::read(&world, Some(&u), class, Some(100)).model.is_none());
    u.complex.mAnimationTime = 99;
    let mut projected = EeUnitsAnimateIn { state: 4, speed_scaled: true, ..Default::default() };
    AnimationSnapshot::read(&world, Some(&u), class, Some(120)).apply_clock(&mut projected);
    assert_eq!((projected.state, projected.time, projected.tick_ms), (4, 99, 120));
    assert_eq!((projected.velocity, projected.max_velocity, projected.yaw_velocity), (4.5, 6., -2.));
    u.complex.mIsFoundation = false;
    world.remove_upgrade(stats);
    assert!(AnimationSnapshot::read(&world, Some(&u), class, Some(100)).model.is_none());
}

#[test]
fn regeneration_checks_healing_and_cargo_before_reading_passengers() {
    use crate::ids::StatsHandle;
    use crate::units::step::UnitStep;
    use crate::world::{Unit, UnitClassUpgrade};
    let mut world = crate::World::new();
    let mut stats = UnitClassUpgrade::new(None);
    stats.fields.mHealingPoints = 3;
    stats.fields.mRegeneration = 4;
    stats.fields.mMaxHitPoints = 9;
    let mut u = Unit::new(true);
    u.unit.mStats = StatsHandle::from_u64(world.register_upgrade(stats));
    u.unit.mHitPoints = 7;
    u.complex.mRegenerationTimer = 13;
    let (key, handle) = world.units_mut().insert(Box::new(u), true);
    assert!(UnitStep::new(&mut world, handle, false).regeneration(true, Some(5)).is_none());
    let state = UnitStep::new(&mut world, handle, false).regeneration(false, Some(5)).unwrap();
    assert_eq!(
        (state.timer, state.tick_ms, state.hit_points, state.regeneration, state.max_hit_points),
        (13, 5, 7, 4, 9)
    );
    world.units_mut().get_mut(key).unwrap().complex.mCargo.push(None);
    assert!(UnitStep::new(&mut world, handle, false).regeneration(true, Some(5)).is_some());
    world.units_mut().get_mut(key).unwrap().unit.mStats = None;
    assert!(UnitStep::new(&mut world, handle, false).regeneration(true, Some(5)).is_none());
    assert_eq!(UnitStep::new(&mut world, handle, false).regeneration(false, Some(5)).unwrap().tick_ms, 0);
}

#[test]
fn horse_weather_preserves_daylight_edges_and_distinguishes_snow_from_storms() {
    use crate::units::step::UnitStep;
    let mut w = crate::World::new();
    let mut map = Box::new(crate::world::Map::new(1.0));
    map.rts.mSize = 1;
    map.rts.mU19561C = 1;
    map.reserve_tiles(1);
    map.reset_grid(1);
    let (index, _) = map.take_next_tile(0.0).unwrap();
    map.set_grid_slot(0, 0, Some(index));
    map.tile_mut(0, 0).unwrap().set_terrain_type(TERRAIN_SNOW);
    w.install_map(map);
    let mut unit = crate::world::Unit::new(true);
    unit.rts.mTileX = -2;
    unit.rts.mTileY = 7;
    let (id, handle) = w.units_mut().insert(Box::new(unit), true);
    for time in [0.075, 0.45, f32::NAN] {
        assert_eq!(UnitStep::new(&mut w, handle, false).breath_weather(time), BreathWeather::Cold);
    }
    assert_eq!(UnitStep::new(&mut w, handle, false).breath_weather(0.1), BreathWeather::CheckStorm([-2, 7]));
    w.units_mut().get_mut(id).unwrap().rts.mTile = Some(crate::ids::TilePos::new(0, 0));
    assert_eq!(UnitStep::new(&mut w, handle, false).breath_weather(0.1), BreathWeather::Cold);
    assert_eq!(UnitStep::new(&mut w, 0, false).breath_weather(0.1), BreathWeather::MissingUnit);
}

#[test]
fn garrison_scan_refreshes_passengers_after_a_heal_but_keeps_the_initial_count() {
    use crate::ids::StatsHandle;
    use crate::world::{Unit, UnitClassUpgrade};
    let mut world = crate::World::new();
    let mut stats = UnitClassUpgrade::new(None);
    stats.fields.mHealingPoints = 4;
    stats.fields.mMaxHitPoints = 11;
    let unit = || Box::new(Unit::new(true));
    let shared = StatsHandle::from_u64(world.register_upgrade(stats));
    let mut cargo = unit();
    cargo.unit.mStats = shared;
    cargo.unit.mHitPoints = 3;
    let (a, first) = world.units_mut().insert(cargo, false);
    let mut cargo = unit();
    cargo.unit.mStats = shared;
    cargo.unit.mHitPoints = 6;
    let (b, second) = world.units_mut().insert(cargo, false);
    let mut carrier = unit();
    carrier.unit.mStats = shared;
    carrier.complex.mCargo.extend([None, Some(a), Some(a)]);
    let (key, handle) = world.units_mut().insert(carrier, false);
    let mut scan = GarrisonScan::new(handle);
    let (target, read) = scan.next_in(&world, handle).unwrap();
    assert_eq!((target, read.hit_points, read.healing, read.max_hit_points), (first, 3, 4, 11));
    let slots = &mut world.units_mut().get_mut(key).unwrap().complex.mCargo;
    slots[2] = Some(b);
    slots.push(Some(a));
    let (target, read) = scan.next_in(&world, handle).unwrap();
    assert_eq!((target, read.hit_points), (second, 6));
    assert!(scan.finished());
    assert!(scan.next_in(&world, handle).is_none());
}

#[test]
fn foundation_graphic_uses_actual_class_while_clock_follows_late_dispatch_state() {
    use crate::ids::ClassId;
    use crate::world::unit_class_fields::GraphicObjectHandle;
    use crate::world::{Unit, UnitClass};
    let mut w = crate::World::new();
    let mut host = UnitClass::new();
    host.fields.mMaxVelocity = 8.;
    let dispatch = w.unit_classes_mut().insert(ClassId::new(7), host);
    let mut farm = UnitClass::new();
    farm.fields.mUnitType = 0x33a;
    w.unit_classes_mut().insert(ClassId::new(6), farm);
    let mut fallow = UnitClass::new();
    fallow.links.mModel = GraphicObjectHandle::from_raw(81);
    w.unit_classes_mut().insert(ClassId::new(0x33b), fallow);
    let mut u = Unit::new(true);
    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    u.unit.mUnitClass = Some(ClassId::new(6));
    u.complex.mIsFoundation = true;
    u.complex.mAnimation = 3;
    let snapshot = AnimationSnapshot::read(&w, Some(&u), dispatch, Some(10));
    assert_eq!(snapshot.model, None);
    assert_eq!(snapshot.fallback_model, 81);
    let graphic = UnitGraphic::read(&w, &u);
    assert_eq!((graphic.model(), graphic.scale(), graphic.attack_state()), (81, None, 0));
    let mut input = EeUnitsAnimateIn { state: snapshot.input.state, speed_scaled: true, ..Default::default() };
    u.complex.mAnimation = 4;
    u.complex.mAnimationTime = 92;
    AnimationSnapshot::read(&w, Some(&u), dispatch, Some(21)).complete_late(&mut input);
    assert!(input.foundation);
    assert_eq!((input.state, input.time, input.tick_ms, input.max_velocity), (3, 92, 21, 8.));
}

#[test]
fn attack_animation_and_picker_use_the_live_upgrade_and_actual_class() {
    use crate::ids::{ClassId, StatsHandle};
    use crate::world::unit_class_fields::GraphicObjectHandle;
    use crate::world::{Unit, UnitClass, UnitClassUpgrade};
    let mut world = crate::World::new();
    let class = ClassId::new(42);
    let mut base = UnitClass::new();
    base.fields.mUnitType = 0x2dc;
    world.unit_classes_mut().insert(class, base);
    let mut stats = UnitClassUpgrade::new(Some(class));
    stats.fields.mScale = 1.5;
    stats.fields.mCanFireOverWalls = true;
    stats.links.mModel = GraphicObjectHandle::from_raw(83);
    let mut unit = Unit::new(true);
    unit.complex.mIsFiringHigh = true;
    unit.unit.mStats = StatsHandle::from_u64(world.register_upgrade(stats));
    assert_eq!(UnitGraphic::read(&world, &unit).attack_state(), 0);
    unit.unit.mUnitClass = Some(class);
    let graphic = UnitGraphic::read(&world, &unit);
    assert_eq!((graphic.model(), graphic.scale(), graphic.attack_state()), (83, Some(1.5), 8));
    unit.complex.mIsSpecialAttack = true;
    assert_eq!(UnitGraphic::read(&world, &unit).attack_state(), 11);
    unit.unit.mStats = None;
    let graphic = UnitGraphic::read(&world, &unit);
    assert_eq!((graphic.model(), graphic.scale(), graphic.attack_state()), (0, None, 0));
}

#[test]
fn only_a_due_idle_loop_draws_from_its_animation_stream() {
    let mut h = Mock::default().with_ms(100);
    h.animation_paused = true;
    h.animation_state = 7;
    h.animation_models.insert(7, EeUnitsAnimateIn { loops: true, hold_time: 101, ..Default::default() });
    h.animation_random.set_seed(0x1234);
    animate(&mut h, 1, 2);
    assert_eq!(h.animation_random.seed(), 0x1234);
    h.animation_models.get_mut(&7).unwrap().hold_time = 100;
    let mut expected = ee_base::random::URandom::new(0x1234);
    let index = if expected.generate() < 0.5 { 7 } else { 8 };
    animate(&mut h, 1, 2);
    assert_eq!(h.animations, [(2, index)]);
    assert_eq!(h.animation_random.seed(), expected.seed);
}
