use super::*;
use std::collections::BTreeMap;

/// A recording host: each statement asked (op, a, b, c), its answer from `answers` keyed by (op, a, b) (0 else);
/// `sequences` answer each ask of (op, a, b) in turn; `floats` fill f for an op.
#[derive(Default)]
struct Mock {
    record: EeUnitsComplexUnitFields,
    source: EeUnitsComplexUnitFields,
    reset_reads: Vec<(usize, bool)>,
    copies: Vec<(usize, CopyStep)>,
    upgrades: BTreeMap<u64, UpgradeLimits>,
    edits: Vec<(usize, LifeUpdate)>,

    log: Vec<(i32, u64, i64, i64, [f32; 4])>,
    answers: BTreeMap<(i32, u64, i64), i64>,
    sequences: BTreeMap<(i32, u64, i64), Vec<i64>>,
    floats: BTreeMap<i32, [f32; 4]>,
}

impl Mock {
    fn answer(mut self, op: i32, a: u64, b: i64, value: i64) -> Self {
        self.answers.insert((op, a, b), value);
        self
    }
    fn sequence(mut self, op: i32, a: u64, b: i64, values: &[i64]) -> Self {
        self.sequences.insert((op, a, b), values.to_vec());
        self
    }
    fn ops(&self) -> Vec<i32> {
        self.log.iter().map(|e| e.0).collect()
    }
    fn count(&self, op: i32) -> usize {
        self.log.iter().filter(|e| e.0 == op).count()
    }
    fn asked(&self, op: i32, a: u64, b: i64) -> bool {
        self.log.iter().any(|e| e.0 == op && e.1 == a && e.2 == b)
    }
    fn at(&self, op: i32) -> usize {
        self.log.iter().position(|e| e.0 == op).unwrap()
    }
}

impl CuHost for Mock {
    fn copy_step(&mut self, handles: [u64; 2], step: CopyStep) {
        assert_eq!(handles, [1, 7]);
        self.copies.push((self.log.len(), step));
        step.apply(&mut self.record, &self.source);
    }

    fn upgrade_limits(&mut self, handle: u64) -> UpgradeLimits {
        self.upgrades.get(&handle).copied().unwrap_or_default()
    }

    fn reset_defaults(&mut self, unit: u64, has_stats: bool) -> EeUnitsComplexResetIn {
        assert_eq!(unit, 1);
        self.reset_reads.push((self.log.len(), has_stats));
        EeUnitsComplexResetIn { reload_time: if has_stats { 1500 } else { 0 }, garrison_count: 4, ..Default::default() }
    }

    fn initial_properties(&mut self, unit: u64, class: u64) -> InitialProperties {
        assert_eq!((unit, class), (1, 50));
        InitialProperties {
            cargo_room: 6,
            collision_radius: 2.25,
            category: CATEGORY_LAND_CITIZEN as u32,
            deletable: false,
        }
    }

    fn update_life(&mut self, unit: u64, change: LifeUpdate) {
        assert_eq!(unit, 1);
        self.edits.push((self.log.len(), change.clone()));
        change.apply(&mut self.record);
    }

    fn graphic_orbital(&mut self, graphic: u64, index: usize) -> EeUnitsOrbital {
        assert_eq!((graphic, index), (30, 0));
        EeUnitsOrbital { speed: 8.0, ..Default::default() }
    }

    fn graphic_wheel(&mut self, graphic: u64, index: usize) -> EeUnitsWheel {
        assert_eq!((graphic, index), (30, 0));
        EeUnitsWheel { radius: 4.0, ..Default::default() }
    }

    fn cu(&mut self, op: i32, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
        assert_eq!(unit, 1);
        self.log.push((op, a, b, c, *f));
        if let Some(v) = self.floats.get(&op) {
            *f = *v;
        }
        if let Some(values) = self.sequences.get_mut(&(op, a, b)) {
            if !values.is_empty() {
                return values.remove(0);
            }
        }
        *self.answers.get(&(op, a, b)).unwrap_or(&0)
    }
}

#[test]
fn copy_from_clones_the_goals_and_ends_with_the_base_copy() {
    let other = 7;
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_SAME_TILE_SIZE, other, 0, 1)
        .sequence(EE_UNITS_CU_UNIT_GOAL_QUEUE_COUNT, other, 0, &[1, 1])
        .answer(EE_UNITS_CU_UNIT_GOAL_QUEUE_COUNT, 1, 0, 1)
        .sequence(EE_UNITS_CU_UNIT_GOAL_COUNT, other, 0, &[1, 1])
        .answer(EE_UNITS_CU_UNIT_GOAL_AT, other, 0, 40)
        .answer(EE_UNITS_CU_GOAL_KIND_OF, 40, 0, GOAL_UNLOAD_TRANSPORT)
        .answer(EE_UNITS_CU_SAME_PLAYER, other, 0, 1)
        .answer(EE_UNITS_CU_GOAL_CLONE, 40, 0, 41)
        .answer(EE_UNITS_CU_CONTAINER, 0, 0, 90)
        .answer(EE_UNITS_CU_BEHAVIOR, 0, 0, 5);
    copy_from(&mut h, 1, other, 8);
    assert_eq!(h.count(EE_UNITS_CU_COPY_LOCATION), 1);
    assert_eq!(h.copies[1], (h.at(EE_UNITS_CU_COPY_LOCATION) + 1, CopyStep::State { same_size: true }));
    assert!(h.asked(EE_UNITS_CU_SET_UNLOAD_TRANSPORT, 40, 0));
    assert!(h.asked(EE_UNITS_CU_QUEUE_PUSH_GOAL, 41, 0));
    assert!(h.asked(EE_UNITS_CU_GOAL_SET_QUEUE_OWNER, 41, 0));
    assert!(h.asked(EE_UNITS_CU_REPLACE_CARGO_WITH_THIS, 90, other as i64));
    assert_eq!(h.copies[3], (h.at(EE_UNITS_CU_UPDATE_CAMOUFLAGE_COMMAND), CopyStep::Scaled(Default::default())));
    assert_eq!(h.copies[4], (h.at(EE_UNITS_CU_MOVE_PASSENGERS), CopyStep::Movement));
    assert_eq!(h.copies[6], (h.at(EE_UNITS_CU_HOME_BASE), CopyStep::Production));
    assert!(h.at(EE_UNITS_CU_MOVE_PASSENGERS) < h.at(EE_UNITS_CU_GOAL_CLONE));
    assert_eq!(h.log.last().map(|e| (e.0, e.1)), Some((EE_UNITS_CU_UNIT_COPY_FROM, 8)));
    // no human: the behaviour is not tested against the table
    assert_eq!(h.count(EE_UNITS_CU_BEHAVIOR_IS), 0);
}

#[test]
fn replacement_scales_using_each_upgrade_and_retains_movement_and_home_links() {
    let mut h = Mock::default().answer(EE_UNITS_CU_UNIT_UPGRADE, 1, 0, 40).answer(EE_UNITS_CU_UNIT_UPGRADE, 7, 0, 41);
    h.upgrades.insert(40, UpgradeLimits { hit_points: 300, power: 80, flight_time: 30, reload_time: 100 });
    h.upgrades.insert(41, UpgradeLimits { hit_points: 100, power: 40, flight_time: 90, reload_time: 200 });
    h.source.mLastHitPoints = 25;
    h.source.mPower = 10;
    h.source.mFlightTime = 60;
    h.source.mReloadTimer = 50;
    h.source.mHomeBase = Some(crate::ids::UnitId::from_parts(7, 1));
    h.source.mU0DC.x = 123.5;
    h.source.mIsDisabled = true;
    copy_from(&mut h, 1, 7, 8);
    let dst = &h.record;
    assert_eq!((dst.mLastHitPoints, dst.mPower, dst.mFlightTime, dst.mReloadTimer), (75, 20, 20, 25));
    assert_eq!(dst.mHomeBase, h.source.mHomeBase);
    assert_eq!(dst.mU0DC.x, 123.5);
    assert!(dst.mIsDisabled);
}

#[test]
fn copy_self_assigns_both_effect_lists_on_the_source_unit() {
    let mut h = Mock::default();
    copy_from(&mut h, 1, 7, 8);
    assert_eq!(h.copies[1].1, CopyStep::State { same_size: false });
    let ops: Vec<_> = h
        .log
        .iter()
        .filter(|op| matches!(op.0, EE_UNITS_CU_SELF_ASSIGN_AREA_EFFECTS | EE_UNITS_CU_SELF_ASSIGN_AFFECTING))
        .map(|op| (op.0, op.1))
        .collect();
    assert_eq!(ops, [(EE_UNITS_CU_SELF_ASSIGN_AREA_EFFECTS, 7), (EE_UNITS_CU_SELF_ASSIGN_AFFECTING, 7)]);
}

#[test]
fn a_humans_copy_drops_harass() {
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_PLAYER_IS_HUMAN, 0, 0, 1)
        .answer(EE_UNITS_CU_BEHAVIOR_IS, 0, BEHAVIOR_HARASS, 1)
        .answer(EE_UNITS_CU_HAS_CLASS, 0, 0, 1)
        .answer(EE_UNITS_CU_CLASS_BEHAVIOR, 0, 0, 33)
        .sequence(EE_UNITS_CU_BEHAVIOR, 0, 0, &[0, 33]);
    copy_from(&mut h, 1, 7, 7);
    assert!(h.asked(EE_UNITS_CU_SET_BEHAVIOR, 0, 0));
    assert!(h.asked(EE_UNITS_CU_SET_BEHAVIOR, 33, 0));
    assert_eq!(h.count(EE_UNITS_CU_BEHAVIOR_IS), 1);
}

#[test]
fn reset_draws_the_heading_and_clears_every_field() {
    let mut h = Mock::default().answer(EE_UNITS_CU_HAS_CLASS, 0, 0, 1).answer(EE_UNITS_CU_HAS_PLAYER, 0, 0, 1).answer(
        EE_UNITS_CU_RANDOM,
        0,
        0,
        bits(0.5),
    );
    reset(&mut h, 1, 4, true);
    assert_eq!(h.count(EE_UNITS_CU_RANDOM), 1);
    assert_eq!(
        h.edits,
        [
            (h.at(EE_UNITS_CU_RESET_WAYPOINTS), LifeUpdate::ResetCollections),
            (h.at(EE_UNITS_CU_AFFECTING_ITEMS_CLEAR) + 1, LifeUpdate::ResetMapState),
            (
                h.at(EE_UNITS_CU_CLASS_BEHAVIOR),
                LifeUpdate::ResetRecord(EeUnitsComplexResetIn {
                    heading: TWO_PI * 0.5,
                    reload_time: 1500,
                    garrison_count: 4,
                    paid_for: true,
                    ..Default::default()
                })
            ),
            (h.at(EE_UNITS_CU_PM_CLEAR_MODEL), LifeUpdate::ResetLinks),
            (h.at(EE_UNITS_CU_PM_RESET_FRAME) + 1, LifeUpdate::ResetAppearance),
            (h.at(crate::units::cu_world::EE_UNITS_CU_HELD_CLEAR) + 1, LifeUpdate::ResetAfterRelease),
        ]
    );
    assert!(h.asked(EE_UNITS_CU_RESIZE_GOAL_QUEUES, 0, 4));
    assert_eq!(h.reset_reads, [(h.at(EE_UNITS_CU_RANDOM) + 1, true)]);
    assert_eq!(h.reset_reads[0].0, h.at(EE_UNITS_CU_IS_LAND_BUILDING));
    assert!(h.at(crate::units::cu_world::EE_UNITS_CU_HELD_CLEAR) > h.at(EE_UNITS_CU_RESIZE_GOAL_QUEUES));
    // no random heading: no draw, no class: the default behaviour
    let mut h = Mock::default().answer(EE_UNITS_CU_BEHAVIOR_TABLE, 0, BEHAVIOR_DEFAULT, 9);
    reset(&mut h, 1, 1, false);
    assert_eq!(h.count(EE_UNITS_CU_RANDOM), 0);
    assert!(h.reset_reads.is_empty());
    assert!(h.asked(EE_UNITS_CU_SET_BEHAVIOR, 9, 0));
}

#[test]
fn reset_without_a_player_reads_only_class_defaults() {
    let mut h = Mock::default().answer(EE_UNITS_CU_HAS_CLASS, 0, 0, 1);
    reset(&mut h, 1, 1, false);
    assert_eq!(h.reset_reads, [(h.at(EE_UNITS_CU_HAS_PLAYER) + 1, false)]);
    assert_eq!((h.record.mGarrisonCount, h.record.mReloadTimer), (4, 0));
}

#[test]
fn init_offsets_a_large_units_placement() {
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_TILE_SIZE, 0, 0, 3)
        .answer(EE_UNITS_CU_CLASS_TILE_SIZE_OF, 50, 0, 3)
        .answer(EE_UNITS_CU_UPGRADE_AREA_TEMPLATE, 60, 2, 12)
        .answer(EE_UNITS_CU_CREATE_AREA_EFFECT, 0, 12, 70);
    init(&mut h, 1, 50, 55, 60, 4);
    // the placement is copied into the body's own (the host's statement; the mock leaves it zero), offset by
    // half the footprint less half a tile and set
    assert!(h.at(EE_UNITS_CU_TRANSFORMATION_COPY) < h.at(EE_UNITS_CU_UNIT_INIT));
    let set = h.log.iter().find(|e| e.0 == crate::units::u12a_small::EE_UNITS_CU_T_PM_SET_LOCATION).unwrap();
    assert_ne!(set.1, 0);
    assert!(h.record.mIsCitizen);
    assert!(!h.record.mIsDeletable);
    assert_eq!((h.record.mCargoRoom, h.record.mCollisionRadius), (6, 2.25));
    assert_eq!(h.edits.last().unwrap().0, h.at(EE_UNITS_CU_UPGRADE_AREA_TEMPLATE));
    assert!(h.asked(EE_UNITS_CU_AREA_EFFECTS_ADD, 70, 0));
    assert!(h.asked(EE_UNITS_CU_EFFECT_DEREFERENCE, 70, 0));
    let (reset_at, _) = h.edits.iter().find(|(_, edit)| matches!(edit, LifeUpdate::ResetRecord(_))).unwrap();
    assert!(h.at(EE_UNITS_CU_UNIT_INIT) < *reset_at);
    assert!(*reset_at < h.at(EE_UNITS_CU_INIT_COLLIDABLE));
}

#[test]
fn free_node_drops_parts_before_clearing_the_model() {
    let mut h = Mock::default();
    h.record.mNumOrbitals = 2;
    h.record.mNumWheels = 1;
    h.record.mOrbitals = vec![EeUnitsOrbital::default(); 2];
    h.record.mWheels.push(EeUnitsWheel::default());
    h.record.mTurretAngles.push(0.3);
    free_node(&mut h, 1);
    assert_eq!(h.edits, [(0, LifeUpdate::FreeParts)]);
    assert_eq!(h.ops(), [EE_UNITS_CU_PM_CLEAR_MODEL, EE_UNITS_CU_UNIT_FREE_NODE]);
    assert!(h.record.mTurretAngles.is_empty() && h.record.mOrbitals.is_empty() && h.record.mWheels.is_empty());
    assert_eq!((h.record.mNumOrbitals, h.record.mNumWheels), (0, 0));
}

#[test]
fn swap_graphic_keeps_the_animation_progress() {
    let (old, new) = (20u64, 30u64);
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_ANIMATION, 0, 0, 1)
        .answer(EE_UNITS_CU_PM_FRAME, 0, 0, 15)
        .answer(EE_UNITS_CU_GRAPHIC_START_FRAME, old, 1, 10)
        .answer(EE_UNITS_CU_GRAPHIC_FRAME_COUNT, old, 1, 10)
        .answer(EE_UNITS_CU_GRAPHIC_START_FRAME, new, 1, 100)
        .answer(EE_UNITS_CU_GRAPHIC_FRAME_COUNT, new, 1, 20)
        .answer(EE_UNITS_CU_GRAPHIC_LAST_FRAME, new, 1, 119)
        .answer(EE_UNITS_CU_FLOAT_TO_LONG, 0, bits(10.0), 10)
        .answer(EE_UNITS_CU_GRAPHIC_ORBITAL_COUNT, new, 0, 1)
        .answer(EE_UNITS_CU_GRAPHIC_WHEEL_COUNT, new, 0, 1)
        .answer(EE_UNITS_CU_GRAPHIC_NUM_PARTS, new, 0, 3)
        .answer(EE_UNITS_CU_GRAPHIC_NUM_PARTS, old, 0, 1);
    h.record.mTurretAngles = vec![0.25, 0.75];
    h.record.mNumOrbitals = 1;
    h.record.mOrbitals.push(EeUnitsOrbital { angle: 1.5, ..Default::default() });

    swap_graphic(&mut h, 1, old, new);
    assert!(h.asked(EE_UNITS_CU_SET_ANIMATION_FRAME, 0, 110));
    assert!(h.asked(EE_UNITS_CU_SET_NEXT_FRAME, 0, 111));
    assert_eq!(h.record.mTurretAngles, [0.25, 0.0, 0.0]);
    assert_eq!((h.record.mNumOrbitals, h.record.mNumWheels), (1, 1));
    assert_eq!((h.record.mOrbitals[0].angle, h.record.mOrbitals[0].speed), (1.5, 8.0));
    assert_eq!(h.record.mWheels[0].radius, 4.0);
}

#[test]
fn clear_goals_stops_at_a_suiting_goal() {
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_GOAL_QUEUE_COUNT, 0, 0, 1)
        .sequence(EE_UNITS_CU_QUEUE_GOAL_COUNT, 0, 0, &[2, 1])
        .answer(EE_UNITS_CU_QUEUE_FRONT_GOAL, 0, 0, 44)
        .answer(EE_UNITS_CU_GOAL_SUITS, 44, 0, 1);
    clear_goals(&mut h, 1, 0);
    assert_eq!(h.count(EE_UNITS_CU_QUEUE_ABANDON_FRONT), 1);
    assert_eq!(h.count(EE_UNITS_CU_CLEAR_ACTIVE_GOAL), 1);
    assert!(h.asked(EE_UNITS_CU_GOAL_START, 44, 0));
    assert_eq!(h.count(EE_UNITS_CU_REFRESH_GOALS), 2);
    // a queue past the count: only the resource cleared
    let mut h = Mock::default();
    clear_goals(&mut h, 1, 3);
    assert_eq!(h.ops(), [EE_UNITS_CU_CLEAR_GATHERED_RESOURCE, EE_UNITS_CU_GOAL_QUEUE_COUNT]);
}

#[test]
fn step_aside_sends_an_idle_unit_to_a_free_ring_tile() {
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_HAS_COMMAND, 0, 0, 1)
        .answer(EE_UNITS_CU_COMMAND_KIND, 0, 0, ACTION_IDLE)
        .answer(EE_UNITS_CU_STATS_MAX_VELOCITY, 0, 0, bits(2.0))
        .answer(EE_UNITS_CU_PLAYER_IS_FRIEND, 9, 0, 1)
        .answer(EE_UNITS_CU_CLASS_TILE_SIZE_OF, 50, 0, 1)
        .answer(EE_UNITS_CU_NEW_LOCATION_GOAL, 0, 0, 77);
    // the tiles are tried from the back (the mock's shuffle leaves them): x 12 taken, (11, 12) free
    h.answers.insert((EE_UNITS_CU_CAN_STAND_ON, 0, 12), 0);
    h.answers.insert((EE_UNITS_CU_CAN_STAND_ON, 0, 11), 1);
    assert!(step_aside(&mut h, 1, 9, 50, 10, 10, false));
    // the ring of a 1-tile footprint: 5 x 5 less the inner 3 x 3 = 16 tiles, shuffled
    assert!(h.log.iter().any(|e| e.0 == EE_UNITS_CU_SCRATCH_TILES_SHUFFLE && e.2 == 16));
    let goal = h.log.iter().find(|e| e.0 == EE_UNITS_CU_NEW_LOCATION_GOAL).unwrap();
    assert_eq!((goal.4[0], goal.4[1]), (11.5, 12.5));
    assert!(h.asked(EE_UNITS_CU_SET_GOAL, 77, 0));
    assert!(h.asked(EE_UNITS_CU_START_ACTION, 0, ACTION_PREPARE_TO_MOVE));
    // an enemy's footprint does not move it
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_HAS_COMMAND, 0, 0, 1)
        .answer(EE_UNITS_CU_COMMAND_KIND, 0, 0, ACTION_IDLE)
        .answer(EE_UNITS_CU_STATS_MAX_VELOCITY, 0, 0, bits(2.0));
    assert!(!step_aside(&mut h, 1, 9, 50, 10, 10, false));
    assert_eq!(h.count(EE_UNITS_CU_SCRATCH_TILES_SHUFFLE), 0);
}

#[test]
fn is_next_to_tile_searches_the_ring_then_the_corners() {
    let mut h = Mock::default().answer(EE_UNITS_CU_GET_TILE_X, 0, 0, 5).answer(EE_UNITS_CU_TILE_Y, 0, 0, 5);
    // (the rings are the view's: the mock's are empty)
    assert!(!is_next_to_tile(&mut h, 1, 4, 4));
    assert_eq!(h.count(EE_UNITS_CU_SCRATCH_SQUARE_RING), 1);
    assert_eq!(h.count(EE_UNITS_CU_SCRATCH_RING_CORNERS), 1);
    let mut h = Mock::default().answer(EE_UNITS_CU_GET_TILE_X, 0, 0, 5).answer(EE_UNITS_CU_TILE_Y, 0, 0, 5);
    assert!(is_next_to_tile(&mut h, 1, 5, 5));
    assert_eq!(h.count(EE_UNITS_CU_SCRATCH_SQUARE_RING), 0);
}

#[test]
fn inactive_cloaks_skip_the_palette_and_repeat_ticks_skip_writes() {
    let mut h = Mock::default();
    assert_eq!(fanaticism_pulse(&mut h, 1, || panic!("inactive cloak read the palette")), None);
    assert_eq!(h.log.len(), 1);
    let mut h = Mock::default().answer(EE_UNITS_CU_IS_CLOAKED, 0, 0, 1).answer(EE_UNITS_CU_GAME_TIME, 0, 0, 99).answer(
        EE_UNITS_CU_CLOAKED,
        0,
        0,
        98,
    );
    assert_eq!(fanaticism_pulse(&mut h, 1, || panic!("expired cloak read the palette")), None);
    assert_eq!(h.count(EE_UNITS_CU_CLEAR_TINT), 1);
    assert_eq!(h.count(EE_UNITS_CU_CLEAR_CLOAKED_TIME), 1);
    let mut h = h.answer(EE_UNITS_CU_CLOAKED, 0, 0, 99);
    assert_eq!(fanaticism_pulse(&mut h, 1, || FanaticismColors { time: 99, ..FanaticismColors::START }), None);
    assert_eq!(h.count(EE_UNITS_CU_SET_COLOR), 1);
}

#[test]
fn the_fanaticism_colour_pulses_once_a_tick() {
    let mut c = FanaticismColors::START;
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_IS_CLOAKED, 0, 0, 1)
        .answer(EE_UNITS_CU_GAME_TIME, 0, 0, 1000)
        .answer(EE_UNITS_CU_CLOAKED, 0, 0, 1250)
        .answer(EE_UNITS_CU_FANATICISM_PERIOD, 0, 0, 500)
        .answer(EE_UNITS_CU_FANATICISM_PARAM, 0, 1, bits(1.0));
    update_fanaticism_color(&mut h, 1, &mut c);
    // phase 250 of 500: half way
    assert_eq!(c.color, [0.5, 0.0, 0.0]);
    assert_eq!(c.time, 1000);
    let set = h.log.iter().find(|e| e.0 == EE_UNITS_CU_SET_COLOR).unwrap();
    assert_eq!(set.4[0], 0.5);
    // the same tick again: no new reading, the colour set again
    update_fanaticism_color(&mut h, 1, &mut c);
    assert_eq!(h.count(EE_UNITS_CU_FANATICISM_PERIOD), 1);
    assert_eq!(h.count(EE_UNITS_CU_SET_COLOR), 2);
    // run out: the tint cleared
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_IS_CLOAKED, 0, 0, 1)
        .answer(EE_UNITS_CU_GAME_TIME, 0, 0, 2000)
        .answer(EE_UNITS_CU_CLOAKED, 0, 0, 1250);
    update_fanaticism_color(&mut h, 1, &mut c);
    assert_eq!(h.count(EE_UNITS_CU_CLEAR_TINT), 1);
    assert_eq!(h.count(EE_UNITS_CU_SET_COLOR), 0);
}

#[test]
fn the_checksum_sums_the_selected_parts_as_longs() {
    let mut h = Mock::default()
        .answer(EE_UNITS_CU_HIT_POINTS, 0, 0, 10)
        .answer(EE_UNITS_CU_TILE_Y, 0, 0, 3)
        .answer(EE_UNITS_CU_GET_TILE_X, 0, 0, 4)
        .answer(EE_UNITS_CU_CHECKSUM_LOCATION, 0, 0, bits(-1.0))
        .answer(EE_UNITS_CU_HAS_ACTIVE_GROUP, 0, 0, 1)
        .answer(EE_UNITS_CU_UNIT_CHECKSUM, 0, 3, 100);
    let x = i64::from((-1.0f32).to_bits() as i32);
    assert_eq!(get_checksum(&mut h, 1, 3), (100 + 17 + 1 + x) as i32 as i64);
    // the goals and effects only with their flags
    assert_eq!(h.count(EE_UNITS_CU_GOAL_QUEUE_COUNT), 0);
    let mut h = Mock::default()
        .sequence(EE_UNITS_CU_GOAL_QUEUE_COUNT, 0, 0, &[1, 1])
        .answer(EE_UNITS_CU_QUEUE_GOAL_COUNT, 0, 0, 2)
        .answer(EE_UNITS_CU_GOAL_CHECKSUM, 0, 0, 5)
        .sequence(EE_UNITS_CU_AREA_EFFECT_COUNT, 0, 0, &[1, 1])
        .answer(EE_UNITS_CU_AREA_EFFECT_CHECKSUM, 0, 0, 7);
    assert_eq!(get_checksum(&mut h, 1, 0x28), 17);
}

#[test]
fn nested_graphic_swaps_keep_their_pending_parts() {
    let outer = LifeUpdate::Wheels(vec![EeUnitsWheel { radius: 4.0, ..Default::default() }]);
    let mut unit = EeUnitsComplexUnitFields::default();
    LifeUpdate::Wheels(vec![EeUnitsWheel { angle: 0.75, ..Default::default() }]).apply(&mut unit);
    outer.apply(&mut unit);
    assert_eq!(unit.mNumWheels, 1);
    assert_eq!((unit.mWheels[0].angle, unit.mWheels[0].radius), (0.75, 4.0));
}

#[test]
fn copy_angles_keeps_destination_media_and_unshared_angles() {
    let src = EeUnitsComplexUnitFields {
        mTurretAngles: vec![1.0, 2.0],
        mNumOrbitals: 1,
        mOrbitals: vec![EeUnitsOrbital { angle: 3.0, ..Default::default() }],
        mNumWheels: 1,
        mWheels: vec![EeUnitsWheel { angle: 4.0, ..Default::default() }],
        ..Default::default()
    };
    let mut dst = EeUnitsComplexUnitFields {
        mTurretAngles: vec![5.0, 6.0],
        mNumOrbitals: 2,
        mOrbitals: vec![EeUnitsOrbital { angle: 7.0, speed: 8.0, ..Default::default() }; 2],
        mNumWheels: 1,
        mWheels: vec![EeUnitsWheel { radius: 9.0, ..Default::default() }],
        ..Default::default()
    };
    copy_part_angles(&mut dst, &src, 1);
    assert_eq!(dst.mTurretAngles, [1.0, 6.0]);
    assert_eq!((dst.mOrbitals[0].angle, dst.mOrbitals[0].speed), (3.0, 8.0));
    assert_eq!(dst.mOrbitals[1].angle, 7.0);
    assert_eq!((dst.mWheels[0].angle, dst.mWheels[0].radius), (4.0, 9.0));
}

#[test]
fn a_different_tile_size_retains_orientation_but_copies_contact_and_variables() {
    let mut src =
        EeUnitsComplexUnitFields { mInitialContactHeading: 1.5, mUnitVariables: vec![4, 5], ..Default::default() };
    src.mInitialContactLocation.y = 7.0;
    src.mAngularVelocity.yaw = 8.0;
    src.mOrientation.pitch = 9.0;
    let mut dst = EeUnitsComplexUnitFields::default();
    copy_state(&mut dst, &src, false);
    assert_eq!(dst.mInitialContactLocation.y, 7.0);
    assert_eq!(dst.mInitialContactHeading, 1.5);
    assert_eq!(dst.mUnitVariables, [4, 5]);
    assert_eq!(dst.mAngularVelocity.yaw, 0.0);
    assert_eq!(dst.mOrientation.pitch, 0.0);
    copy_state(&mut dst, &src, true);
    src.mUnitVariables.clear();
    assert_eq!(dst.mUnitVariables, [4, 5]);
    assert_eq!(dst.mAngularVelocity.yaw, 8.0);
    assert_eq!(dst.mOrientation.pitch, 9.0);
}

#[test]
fn reset_keeps_the_holder_and_fire_effect_until_release() {
    let id = Some(crate::ids::UnitId::from_parts(4, 1));
    let mut cx = EeUnitsComplexUnitFields {
        mUnitVariables: vec![7, 8, 9, 10],
        mCargo: vec![id],
        mHeldUnits: vec![id],
        mHolder: id,
        mMine: id,
        mOwner: id,
        ..Default::default()
    };
    cx.mFireEffect.mValue = 44;
    cx.mAngularVelocity.yaw = 2.0;
    cx.mOrientation.pitch = 4.0;
    reset_collections(&mut cx);
    assert!(cx.mCargo.is_empty());
    assert_eq!(cx.mUnitVariables.len(), 4);
    reset_map_state(&mut cx);
    assert_eq!(cx.mUnitVariables, [0; 3]);
    assert_eq!((cx.mU0DC.x, cx.mU0DC.y), (-10000.0, -10000.0));
    assert_eq!(cx.mOwner, id);
    reset_links(&mut cx);
    assert_eq!(cx.mOwner, None);
    assert_eq!((cx.mCollisionTile.mX, cx.mCollisionTile.mY), (-10000, -10000));
    assert_eq!(cx.mConversionEffect.mValue, u32::MAX);
    assert_eq!(cx.mHealEffect.mValue, u32::MAX);
    assert_eq!(cx.mMine, id);
    reset_appearance(&mut cx);
    assert_eq!(cx.mMine, None);
    assert_eq!(cx.mOrientation, Default::default());
    assert_eq!(cx.mAngularVelocity, Default::default());
    assert_eq!((cx.mColor.red, cx.mColor.green, cx.mColor.blue), (1.0, 1.0, 1.0));
    assert_eq!(cx.mHeldUnits, [id]);
    assert_eq!(cx.mHolder, id);
    assert_eq!(cx.mFireEffect.mValue, 44);
    reset_after_release(&mut cx);
    assert_eq!(cx.mHolder, None);
    assert_eq!(cx.mFireEffect.mValue, 0);
}
