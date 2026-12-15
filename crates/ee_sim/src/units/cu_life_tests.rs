use super::*;
use crate::units::cu_records::{ClassField, Query, Trace};
use std::collections::BTreeMap;

/// A recording host: each statement asked (op, a, b, c), its answer from `answers` keyed by (op, a, b) (0 else);
/// `sequences` answer each ask of (op, a, b) in turn; `floats` fill f for an op.
#[derive(Default)]
struct Mock {
    placement: Option<[[f32; 4]; 4]>,
    record: EeUnitsComplexUnitFields,
    source: EeUnitsComplexUnitFields,
    reset_reads: Vec<(usize, bool)>,
    copies: Vec<(usize, CopyStep)>,
    upgrades: BTreeMap<u64, UpgradeLimits>,
    edits: Vec<(usize, LifeUpdate)>,

    log: Vec<(Trace, u64, i64, i64, [f32; 4])>,
    answers: BTreeMap<(Trace, u64, i64), i64>,
    sequences: BTreeMap<(Trace, u64, i64), Vec<i64>>,
    floats: BTreeMap<Trace, [f32; 4]>,
}

impl Mock {
    fn answer(mut self, op: Trace, a: u64, b: i64, value: i64) -> Self {
        self.answers.insert((op, a, b), value);
        self
    }
    fn sequence(mut self, op: Trace, a: u64, b: i64, values: &[i64]) -> Self {
        self.sequences.insert((op, a, b), values.to_vec());
        self
    }
    fn ops(&self) -> Vec<Trace> {
        self.log.iter().map(|e| e.0).collect()
    }
    fn count(&self, op: Trace) -> usize {
        self.log.iter().filter(|e| e.0 == op).count()
    }
    fn asked(&self, op: Trace, a: u64, b: i64) -> bool {
        self.log.iter().any(|e| e.0 == op && e.1 == a && e.2 == b)
    }
    fn at(&self, op: Trace) -> usize {
        self.log.iter().position(|e| e.0 == op).unwrap()
    }
}

impl CuHost for Mock {
    fn pm_set_location(&mut self, unit: u64, m: &[[f32; 4]; 4]) {
        self.placement = Some(*m);
        self.record(Trace::TPmSetLocation, unit, 0, 0, 0, &mut [0.0; 4]);
    }
    fn begin_copy(&mut self, unit: u64, source: u64) -> Option<u64> {
        assert_eq!(source, 8);
        self.copy_step([unit, 7], CopyStep::ProjectileStart);
        Some(7)
    }

    fn copy_step(&mut self, handles: [u64; 2], step: CopyStep) {
        assert_eq!(handles, [1, 7]);
        if step == CopyStep::WaypointsAndBuildQueue {
            self.record(Trace::CopyWaypoints, handles[0], handles[1], 0, 0, &mut [0.0; 4]);
        }
        self.copies.push((self.log.len(), step));
        let limits = step.limits(|h| self.upgrades.get(&h).copied().unwrap_or_default());
        step.apply(&mut self.record, &self.source, limits);
    }

    fn reset_defaults(&mut self, unit: u64, has_stats: bool) -> EeUnitsComplexResetIn {
        assert_eq!(unit, 1);
        self.reset_reads.push((self.log.len(), has_stats));
        EeUnitsComplexResetIn { reload_time: if has_stats { 1500 } else { 0 }, garrison_count: 4, ..Default::default() }
    }

    fn update_life(&mut self, unit: u64, change: LifeUpdate) {
        assert_eq!(unit, 1);
        self.edits.push((self.log.len(), change.clone()));
        change.apply(&mut self.record);
    }

    fn graphic_components(&mut self, graphic: &crate::units::cu_body::AnimationModel) -> GraphicComponents {
        assert_eq!(graphic.handle, 30);
        GraphicComponents {
            turrets: 3,
            orbitals: vec![EeUnitsOrbital { speed: 8.0, ..Default::default() }],
            wheels: vec![EeUnitsWheel { radius: 4.0, ..Default::default() }],
        }
    }

    fn record(&mut self, op: Trace, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
        assert_eq!(unit, op.subject(1));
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
        .answer(Trace::Read(Query::SameTileSize(0)), other, 0, 1)
        .sequence(Trace::UnitGoalQueueCount, other, 0, &[1, 1])
        .answer(Trace::UnitGoalQueueCount, 1, 0, 1)
        .sequence(Trace::UnitGoalCount, other, 0, &[1, 1])
        .answer(Trace::UnitGoalAt, other, 0, 40)
        .answer(Trace::GoalKindOf, 40, 0, i64::from(GOAL_UNLOAD_TRANSPORT))
        .answer(Trace::Read(Query::SamePlayer(0)), other, 0, 1)
        .answer(Trace::GoalClone, 40, 0, 41)
        .answer(Trace::Read(Query::Container), 0, 0, 90);
    let mut transferred = None;
    assert!(copy_from(&mut h, 1, 8, |h, src, _| {
        assert_eq!(src, other);
        transferred = Some(h.log.len());
    }));
    let transfer = transferred.expect("transfer called after movement");
    assert_eq!(h.count(Trace::CopyLocation), 1);
    assert_eq!(h.copies[1], (h.at(Trace::CopyLocation) + 1, CopyStep::State { same_size: true }));
    assert!(h.asked(Trace::SetUnloadTransport, 40, 0));
    assert!(h.asked(Trace::QueuePushGoal, 41, 0));
    assert!(h.asked(Trace::GoalSetQueueOwner, 41, 0));
    assert!(h.asked(Trace::ReplaceCargoWithThis, 90, other as i64));
    assert_eq!(
        h.copies[3],
        (
            h.at(Trace::UpdateCamouflageCommand),
            CopyStep::Scaled { src_upgrade: 0, dst_upgrade: 0, copy_cloakable: false }
        )
    );
    assert_eq!(h.copies[4], (transfer, CopyStep::Movement));
    assert_eq!(h.copies[5], (h.at(Trace::CopyWaypoints) + 1, CopyStep::WaypointsAndBuildQueue));
    assert_eq!(h.copies[6], (h.at(Trace::Read(Query::HomeBase)), CopyStep::Production));
    assert_eq!(transfer, h.at(Trace::TakeOverLoad));
    assert!(transfer < h.at(Trace::GoalClone));
    assert_eq!(h.log.last().map(|e| (e.0, e.1)), Some((Trace::UnitCopyFrom, 8)));
    assert_eq!(h.copies[1].0, h.at(Trace::RestoreBehavior));
    assert_eq!(h.copies[2].0, h.at(Trace::RestoreBehavior) + 1);
}

#[test]
fn replacement_scales_using_each_upgrade_and_retains_movement_and_home_links() {
    let mut h = Mock::default().answer(Trace::UnitUpgrade, 1, 0, 40).answer(Trace::UnitUpgrade, 7, 0, 41);
    h.upgrades.insert(40, UpgradeLimits { hit_points: 300, power: 80, flight_time: 30, reload_time: 100 });
    h.upgrades.insert(41, UpgradeLimits { hit_points: 100, power: 40, flight_time: 90, reload_time: 200 });
    h.source.mLastHitPoints = 25;
    h.source.mPower = 10;
    h.source.mFlightTime = 60;
    h.source.mReloadTimer = 50;
    h.source.mHomeBase = Some(crate::ids::UnitId::from_parts(7, 1));
    h.source.mU0DC.x = 123.5;
    h.source.mIsDisabled = true;
    assert!(copy_from(&mut h, 1, 8, |_, _, _| {}));
    let dst = &h.record;
    assert_eq!((dst.mLastHitPoints, dst.mPower, dst.mFlightTime, dst.mReloadTimer), (75, 20, 20, 25));
    assert_eq!(dst.mHomeBase, h.source.mHomeBase);
    assert_eq!(dst.mU0DC.x, 123.5);
    assert!(dst.mIsDisabled);
}

#[test]
fn copy_self_assigns_both_effect_lists_on_the_source_unit() {
    let mut h = Mock::default();
    assert!(copy_from(&mut h, 1, 8, |_, _, _| {}));
    assert_eq!(h.copies[1].1, CopyStep::State { same_size: false });
    let ops: Vec<_> = h
        .log
        .iter()
        .filter(|op| matches!(op.0, Trace::ClearGenerated | Trace::ClearAffecting))
        .map(|op| (op.0, op.1))
        .collect();
    assert_eq!(ops, [(Trace::ClearGenerated, 7), (Trace::ClearAffecting, 7)]);
}

#[test]
fn a_humans_copy_drops_harass_and_cautious_but_keeps_other_behaviors() {
    let class = Some(BehaviorId::new(7));
    for current in [Some(BEHAVIOR_HARASS), Some(BEHAVIOR_CAUTIOUS)] {
        assert_eq!(inherited_behavior(current, true, class, |_| true), class);
        assert_eq!(inherited_behavior(current, false, class, |_| true), current);
    }
    assert_eq!(inherited_behavior(class, true, None, |_| true), class);
    assert_eq!(inherited_behavior(None, false, class, |id| *id == BEHAVIOR_DEFAULT), Some(BEHAVIOR_DEFAULT));
    assert_eq!(inherited_behavior(class, false, class, |_| false), None);
    assert_eq!(reset_behavior(false, None, |_| true), Some(BEHAVIOR_DEFAULT));
    assert_eq!(reset_behavior(true, None, |_| true), None);
    assert_eq!(reset_behavior(true, class, |_| true), class);
}

#[test]
fn reset_draws_the_heading_and_clears_every_field() {
    let mut h = Mock::default().answer(Trace::Read(Query::HasClass), 0, 0, 1).answer(Trace::HasPlayer, 0, 0, 1).answer(
        Trace::Random,
        0,
        0,
        bits(0.5),
    );
    reset(&mut h, 1, 4, true);
    assert_eq!(h.count(Trace::Random), 1);
    assert_eq!(
        h.edits,
        [
            (0, LifeUpdate::ResetCollections),
            (h.at(Trace::ClearAffecting) + 1, LifeUpdate::ResetMapState),
            (
                h.at(Trace::ResetLinks),
                LifeUpdate::ResetRecord(EeUnitsComplexResetIn {
                    heading: TWO_PI * 0.5,
                    reload_time: 1500,
                    garrison_count: 4,
                    paid_for: true,
                    ..Default::default()
                })
            ),
            (h.at(Trace::SetModelFrame) + 1, LifeUpdate::ResetAppearance { queues: 4 }),
            (h.at(Trace::SetClearHeld) + 1, LifeUpdate::ResetAfterRelease),
        ]
    );
    assert_eq!(h.reset_reads, [(h.at(Trace::Random) + 1, true)]);
    assert_eq!(h.reset_reads[0].0, h.at(Trace::IsLandBuilding));
    assert!(h.at(Trace::SetClearHeld) > h.at(Trace::SetModelFrame));
    // no random heading: no draw, no class: the default behaviour
    assert!(h.asked(Trace::ResetLinks, 0, 1));
    assert_eq!(h.at(Trace::ResetLinks) + 1, h.at(Trace::ClearModel));
    let mut h = Mock::default();
    reset(&mut h, 1, 1, false);
    assert_eq!(h.count(Trace::Random), 0);
    assert!(h.reset_reads.is_empty());
    assert!(h.asked(Trace::ResetLinks, 0, 0));
}

#[test]
fn resetting_waypoints_and_queues_detaches_goals_before_destruction() {
    let mut u = crate::world::Unit::new(true);
    let path = u.waypoints.insert(Box::default());
    path.add([1.0; 3], [0.0; 3]);
    for id in 1..=2 {
        u.push_owned_goal_queue(Box::new(crate::units::goals::EeUnitsGoalQueue {
            goals: vec![id],
            ..Default::default()
        }));
    }
    let QueueCleanup::Removed(queues) = LifeUpdate::ResetCollections.apply_to_unit(&mut u) else { panic!() };
    assert_eq!(queues[0].goals, [1]);
    assert_eq!(queues[1].goals, [2]);
    assert!(u.waypoints.as_ref().unwrap().is_empty());
    assert!(u.goal_queues().is_empty());
    assert!(matches!(LifeUpdate::ResetAppearance { queues: 3 }.apply_to_unit(&mut u), QueueCleanup::Done));
    assert_eq!(u.goal_queues().len(), 3);
    let QueueCleanup::Excess(queue, remaining) = (LifeUpdate::ResetAppearance { queues: 1 }).apply_to_unit(&mut u)
    else {
        panic!()
    };
    assert_eq!((remaining, u.goal_queues().len()), (1, 2));
    assert_eq!(queue.unit, u.as_handle());
    assert!(matches!(QueueCleanup::pop(&mut u, remaining), QueueCleanup::Excess(_, 0)));
    assert_eq!(u.goal_queues().len(), 1);
}

#[test]
fn reset_without_a_player_reads_only_class_defaults() {
    let mut h = Mock::default().answer(Trace::Read(Query::HasClass), 0, 0, 1);
    reset(&mut h, 1, 1, false);
    assert_eq!(h.reset_reads, [(h.at(Trace::HasPlayer) + 1, false)]);
    assert_eq!((h.record.mGarrisonCount, h.record.mReloadTimer), (4, 0));
}

#[test]
fn init_offsets_a_large_units_placement() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Class(ClassField::TileSize)), 0, 0, 3)
        .answer(Trace::Read(Query::SelectedClass(0, ClassField::TileSize)), 50, 0, 3)
        .answer(Trace::UpgradeAreaTemplate, 60, 2, 12)
        .answer(Trace::CreateAreaEffect, 0, 12, 70);
    let mut placement = [[0.0; 4]; 4];
    placement[0][3] = 10.5;
    placement[1][3] = -7.25;
    placement[2][3] = 5.0;
    init(&mut h, 1, 50, placement, 60, 4);
    assert!(h.at(Trace::UnitInit) < h.at(Trace::TPmSetLocation));
    let set = h.placement.unwrap();
    assert_eq!((set[0][3], set[1][3], set[2][3]), (11.5, -6.25, 5.0));
    assert_eq!((placement[0][3], placement[1][3]), (10.5, -7.25));
    assert!(h.asked(Trace::InitializeClass, 50, 0));
    assert!(h.at(Trace::TPmSetLocation) < h.at(Trace::InitializeClass));
    assert!(h.at(Trace::InitializeClass) < h.at(Trace::UpgradeAreaTemplate));
    assert!(h.asked(Trace::AddGeneratedEffect, 70, 0));
    assert!(h.asked(Trace::EffectDereference, 70, 0));
    let (reset_at, _) = h.edits.iter().find(|(_, edit)| matches!(edit, LifeUpdate::ResetRecord(_))).unwrap();
    assert!(h.at(Trace::UnitInit) < *reset_at);
    assert!(*reset_at < h.at(Trace::InitializeCollision));
}

#[test]
fn final_release_prepares_parts_before_the_model_and_clears_holders_after_the_node() {
    use crate::units::cu_records::Release;
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    unit.rts.mIsValid = false;
    unit.rts.mUnitID = u32::MAX;
    unit.complex.mTurretAngles.push(0.3);
    let (id, handle) = world.units_mut().insert(unit, false);
    let released = UnitStep::new(&mut world, handle, false).release(|_, _| ());
    let Some(Release::Complex(pending)) = released else { panic!("expected a final release") };
    assert_eq!(world.units().holders(id), Some(1));
    assert!(world.units().get(id).unwrap().complex.mTurretAngles.is_empty());
    assert!(pending
        .finish_free_node(
            UnitStep::new(&mut world, handle, false),
            crate::units::cu_small::ModelPlacement::cleared(),
            true
        )
        .unwrap());
    assert!(world.units().get(id).unwrap().rts.mIsNodeFreed);
    assert_eq!(world.units().holders(id), Some(0));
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
    assert_eq!(h.ops(), [Trace::ClearModel, Trace::UnitFreeNode]);
    assert!(h.record.mTurretAngles.is_empty() && h.record.mOrbitals.is_empty() && h.record.mWheels.is_empty());
    assert_eq!((h.record.mNumOrbitals, h.record.mNumWheels), (0, 0));
}

#[test]
fn swap_graphic_keeps_the_animation_progress() {
    let (old, new) = (20u64, 30u64);
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Animation), 0, 0, 1)
        .answer(Trace::ModelFrame, 0, 0, 15)
        .answer(Trace::GraphicStartFrame, old, 1, 10)
        .answer(Trace::GraphicFrameCount, old, 1, 10)
        .answer(Trace::GraphicStartFrame, new, 1, 100)
        .answer(Trace::GraphicFrameCount, new, 1, 20)
        .answer(Trace::GraphicLastFrame, new, 1, 119)
        .answer(Trace::FloatToLong, 0, bits(10.0), 10)
        .answer(Trace::GraphicNumParts, old, 0, 1);
    h.record.mTurretAngles = vec![0.25, 0.75];
    h.record.mNumOrbitals = 1;
    h.record.mOrbitals.push(EeUnitsOrbital { angle: 1.5, ..Default::default() });

    swap_graphic(&mut h, 1, old, new);
    assert!(h.asked(Trace::SetAnimationFrame, 0, 110));
    assert!(h.asked(Trace::SetNextFrame, 0, 111));
    assert_eq!(h.record.mTurretAngles, [0.25, 0.0, 0.0]);
    assert_eq!((h.record.mNumOrbitals, h.record.mNumWheels), (1, 1));
    assert_eq!((h.record.mOrbitals[0].angle, h.record.mOrbitals[0].speed), (1.5, 8.0));
    assert_eq!(h.record.mWheels[0].radius, 4.0);
}

#[test]
fn clear_goals_stops_at_a_suiting_goal() {
    let mut h = Mock::default()
        .answer(Trace::GoalQueueCount, 0, 0, 1)
        .sequence(Trace::QueueGoalCount, 0, 0, &[2, 1])
        .answer(Trace::QueueFrontGoal, 0, 0, 44)
        .answer(Trace::GoalSuits, 44, 0, 1);
    clear_goals(&mut h, 1, 0);
    assert_eq!(h.count(Trace::QueueAbandonFront), 1);
    assert_eq!(h.count(Trace::SetClearActiveGoal), 1);
    assert!(h.asked(Trace::GoalStart, 44, 0));
    assert_eq!(h.count(Trace::RefreshGoals), 2);
    // a queue past the count: only the resource cleared
    let mut h = Mock::default();
    clear_goals(&mut h, 1, 3);
    assert_eq!(h.ops(), [Trace::ClearGatheredResource, Trace::GoalQueueCount]);
}

#[test]
fn step_aside_sends_an_idle_unit_to_a_free_ring_tile() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HasCommand), 0, 0, 1)
        .answer(Trace::CommandType, 0, 0, ACTION_IDLE)
        .answer(Trace::ReadFloat(FloatField::MaxVelocity), 0, 0, bits(2.0))
        .answer(Trace::Read(Query::Friend(0)), 9, 0, 1)
        .answer(Trace::Read(Query::SelectedClass(0, ClassField::TileSize)), 50, 0, 1)
        .answer(Trace::NewLocationGoal, 0, 0, 77);
    // the tiles are tried from the back (the mock's shuffle leaves them): x 12 taken, (11, 12) free
    h.answers.insert((Trace::CanStandOn, 0, 12), 0);
    h.answers.insert((Trace::CanStandOn, 0, 11), 1);
    assert!(step_aside(&mut h, 1, 9, 50, 10, 10, false));
    // the ring of a 1-tile footprint: 5 x 5 less the inner 3 x 3 = 16 tiles, shuffled
    assert!(h.log.iter().any(|e| e.0 == Trace::ScratchTilesShuffle && e.2 == 16));
    let goal = h.log.iter().find(|e| e.0 == Trace::NewLocationGoal).unwrap();
    assert_eq!((goal.4[0], goal.4[1]), (11.5, 12.5));
    assert!(h.asked(Trace::SetGoal, 77, 0));
    assert!(h.asked(Trace::StartAction, 0, ACTION_PREPARE_TO_MOVE));
    // an enemy's footprint does not move it
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HasCommand), 0, 0, 1)
        .answer(Trace::CommandType, 0, 0, ACTION_IDLE)
        .answer(Trace::ReadFloat(FloatField::MaxVelocity), 0, 0, bits(2.0));
    assert!(!step_aside(&mut h, 1, 9, 50, 10, 10, false));
    assert_eq!(h.count(Trace::ScratchTilesShuffle), 0);
}

#[test]
fn is_next_to_tile_searches_the_ring_then_the_corners() {
    let mut h = Mock::default().answer(Trace::Read(Query::TileX), 0, 0, 5).answer(Trace::Read(Query::TileY), 0, 0, 5);
    // (the rings are the view's: the mock's are empty)
    assert!(!is_next_to_tile(&mut h, 1, 4, 4));
    assert_eq!(h.count(Trace::ScratchSquareRing), 1);
    assert_eq!(h.count(Trace::ScratchRingCorners), 1);
    let mut h = Mock::default().answer(Trace::Read(Query::TileX), 0, 0, 5).answer(Trace::Read(Query::TileY), 0, 0, 5);
    assert!(is_next_to_tile(&mut h, 1, 5, 5));
    assert_eq!(h.count(Trace::ScratchSquareRing), 0);
}

#[test]
fn inactive_cloaks_skip_the_palette_and_repeat_ticks_skip_writes() {
    let mut h = Mock::default();
    assert_eq!(fanaticism_pulse(&mut h, 1, || panic!("inactive cloak read the palette")), None);
    assert_eq!(h.log.len(), 1);
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HasCloakTime), 0, 0, 1)
        .answer(Trace::GameTime, 0, 0, 99)
        .answer(Trace::Read(Query::CloakTime), 0, 0, 98);
    assert_eq!(fanaticism_pulse(&mut h, 1, || panic!("expired cloak read the palette")), None);
    assert_eq!(h.count(Trace::SetTinted), 1);
    assert_eq!(h.count(Trace::SetClearCloakedTime), 1);
    let mut h = h.answer(Trace::Read(Query::CloakTime), 0, 0, 99);
    assert_eq!(fanaticism_pulse(&mut h, 1, || FanaticismColors { time: 99, ..FanaticismColors::START }), None);
    assert_eq!(h.count(Trace::SetColor), 1);
}

#[test]
fn world_pulse_skips_expired_and_repeat_samples_and_rechecks_the_generation() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mIsTinted = true;
    let (key, handle) = world.units_mut().insert(unit, true);
    assert!(PulseSample::begin(UnitStep::new(&mut world, handle, false), 1).is_none());
    world.units_mut().get_mut(key).unwrap().complex.mCloaked = 1250;
    let sample = PulseSample::begin(UnitStep::new(&mut world, handle, false), 1000).unwrap();
    assert!(std::sync::Arc::ptr_eq(&sample.effects, &world.shared.graphic_effects));
    let params = [1., 0., 0., 0., 0., 0.];
    sample.finish(UnitStep::new(&mut world, handle, false), 500, params);
    let palette = world.fanaticism_colors;
    assert_eq!(palette.color, [0.5, 0., 0.]);
    assert_eq!(palette.time, 1000);
    world.units_mut().get_mut(key).unwrap().complex.mColor.red = 0.;
    assert!(PulseSample::begin(UnitStep::new(&mut world, handle, false), 1000).is_none());
    assert_eq!(world.units().get(key).unwrap().complex.mColor.red, 0.5);
    let pending = PulseSample::begin(UnitStep::new(&mut world, handle, false), 1250).unwrap();
    assert!(PulseSample::begin(UnitStep::new(&mut world, handle, false), 1251).is_none());
    let c = &world.units().get(key).unwrap().complex;
    assert!(!c.mIsTinted);
    assert_eq!(c.mCloaked, 0);
    world.units_mut().remove(key);
    let (_, other) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    pending.finish(UnitStep::new(&mut world, other, false), 500, params);
    assert_eq!(world.fanaticism_colors, palette);
}

#[test]
fn the_fanaticism_colour_pulses_once_a_tick() {
    let mut world = crate::World::new();
    let c = &mut world.fanaticism_colors;
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HasCloakTime), 0, 0, 1)
        .answer(Trace::GameTime, 0, 0, 1000)
        .answer(Trace::Read(Query::CloakTime), 0, 0, 1250)
        .answer(Trace::FanaticismPeriod, 0, 0, 500)
        .answer(Trace::FanaticismParam, 0, 1, bits(1.0));
    update_fanaticism_color(&mut h, 1, c);
    // phase 250 of 500: half way
    assert_eq!(c.color, [0.5, 0.0, 0.0]);
    assert_eq!(c.time, 1000);
    let set = h.log.iter().find(|e| e.0 == Trace::SetColor).unwrap();
    assert_eq!(set.4[0], 0.5);
    // the same tick again: no new reading, the colour set again
    update_fanaticism_color(&mut h, 1, c);
    assert_eq!(h.count(Trace::FanaticismPeriod), 1);
    assert_eq!(h.count(Trace::SetColor), 2);
    // run out: the tint cleared
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HasCloakTime), 0, 0, 1)
        .answer(Trace::GameTime, 0, 0, 2000)
        .answer(Trace::Read(Query::CloakTime), 0, 0, 1250);
    update_fanaticism_color(&mut h, 1, c);
    assert_eq!(h.count(Trace::SetTinted), 1);
    assert_eq!(h.count(Trace::SetColor), 0);
}

#[test]
fn the_checksum_sums_the_selected_parts_as_longs() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HitPoints), 0, 0, 10)
        .answer(Trace::Read(Query::TileY), 0, 0, 3)
        .answer(Trace::Read(Query::TileX), 0, 0, 4)
        .answer(Trace::Read(Query::ComplexLocation(0)), 0, 0, bits(-1.0))
        .answer(Trace::Read(Query::HasActiveGroup), 0, 0, 1)
        .answer(Trace::UnitChecksum, 0, 3, 100);
    let x = i64::from((-1.0f32).to_bits() as i32);
    assert_eq!(get_checksum(&mut h, 1, 3), (100 + 17 + 1 + x) as i32 as i64);
    // the goals and effects only with their flags
    assert_eq!(h.count(Trace::GoalQueueCount), 0);
    let mut h = Mock::default()
        .sequence(Trace::GoalQueueCount, 0, 0, &[1, 1])
        .answer(Trace::QueueGoalCount, 0, 0, 2)
        .answer(Trace::GoalChecksum, 0, 0, 5)
        .sequence(Trace::GeneratedCount, 0, 0, &[1, 1])
        .answer(Trace::AreaEffectChecksum, 0, 0, 7);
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

#[test]
fn scaled_copy_resolves_both_upgrades_before_editing_the_destination() {
    let mut world = crate::World::new();
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mMaxHitPoints = 100;
    let from = world.register_upgrade(stats);
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mMaxHitPoints = 300;
    let to = world.register_upgrade(stats);
    let mut u = Box::new(crate::world::Unit::new(true));
    u.complex.mLastHitPoints = 25;
    let (src_id, src) = world.units_mut().insert(u, false);
    let (dst_id, dst) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    CopyStep::Scaled { src_upgrade: from, dst_upgrade: to, copy_cloakable: false }.apply_in(&mut world, [dst, src]);
    assert_eq!(world.units().get(dst_id).unwrap().complex.mLastHitPoints, 75);
    assert_eq!(world.units().get(src_id).unwrap().complex.mLastHitPoints, 25);
}

#[test]
fn copy_queues_preserves_absent_paths_and_clones_existing_ones() {
    use crate::world::Unit;
    let mut world = crate::World::new();
    let (source, src) = world.units_mut().insert(Box::new(Unit::new(true)), false);
    let (target, dst) = world.units_mut().insert(Box::new(Unit::new(true)), false);
    let u = world.units_mut().get_mut(target).unwrap();
    u.waypoints.insert(Box::default()).add([1.; 3], [0.; 3]);
    u.complex.mBuildQueue.push(Default::default());
    CopyStep::WaypointsAndBuildQueue.apply_in(&mut world, [dst, src]);
    let u = world.units().get(target).unwrap();
    assert!(u.complex.mBuildQueue.is_empty());
    assert_eq!(u.waypoints.as_ref().unwrap().locations(), [[1.; 3]]);
    let u = world.units_mut().get_mut(source).unwrap();
    u.waypoints.insert(Box::default()).add([2.; 3], [0.; 3]);
    u.complex.mBuildQueue.push(Default::default());
    CopyStep::WaypointsAndBuildQueue.apply_in(&mut world, [dst, src]);
    let u = world.units_mut().get_mut(source).unwrap();
    u.waypoints.as_mut().unwrap().clear();
    u.complex.mBuildQueue.clear();
    let u = world.units().get(target).unwrap();
    assert_eq!(u.complex.mBuildQueue.len(), 1);
    assert_eq!(u.waypoints.as_ref().unwrap().locations(), [[2.; 3]]);
}

#[test]
fn movement_copy_samples_owners_before_reentrant_passenger_transfers() {
    use crate::units::step::UnitStep;
    use crate::world::{player::Player, Unit};
    let mut w = crate::World::new();
    let p = crate::ids::PlayerId::new(1).unwrap();
    w.set_player(p, Box::new(Player::new()));
    let mut source = Box::new(Unit::new(true));
    source.complex.mLastMapPosition.x = 4.5;
    let (key, src) = w.units_mut().insert(source, true);
    let (id, dst) = w.units_mut().insert(Box::new(Unit::new(true)), true);
    let same = UnitStep::new(&mut w, dst, false).copy_movement(src);
    assert_eq!(same, PassengerTransfer::default());
    assert_eq!(w.units().get(id).unwrap().complex.mLastMapPosition.x, 4.5);
    w.units_mut().get_mut(id).unwrap().rts.mPlayer = Some(p);
    let owners = UnitStep::new(&mut w, dst, false).copy_movement(src);
    assert_eq!(owners, PassengerTransfer { player: w.player_handle(p), conversion: true });
    w.units_mut().get_mut(key).unwrap().rts.mPlayer = Some(p);
    assert!(owners.conversion);
    assert!(!UnitStep::new(&mut w, dst, false).copy_movement(src).conversion);
    w.units_mut().get_mut(id).unwrap().rts.mPlayer = None;
    assert!(UnitStep::new(&mut w, dst, false).copy_movement(0).conversion);
}

#[test]
fn copy_dispatch_uses_live_kinds_before_animation() {
    use crate::units::{kinds::EE_OBJECT_COMPLEX_UNIT, step::UnitStep};
    use crate::world::Unit;
    let mut w = crate::World::new();
    let mut source = Box::new(Unit::new(true));
    source.complex.mProjectileStart.x = 9.0;
    source.rts.mObjectKind.mValue = EE_OBJECT_COMPLEX_UNIT;
    let (src_id, src) = w.units_mut().insert(source, true);
    let (id, dst) = w.units_mut().insert(Box::new(Unit::new(true)), true);
    w.units_mut().get_mut(id).unwrap().rts.mObjectKind.mValue = 0;
    assert_eq!(UnitStep::new(&mut w, dst, false).begin_copy(src), None);
    w.units_mut().get_mut(id).unwrap().rts.mObjectKind.mValue = EE_OBJECT_COMPLEX_UNIT;
    assert_eq!(UnitStep::new(&mut w, dst, false).begin_copy(dst), Some(dst));
    assert_eq!(UnitStep::new(&mut w, dst, false).begin_copy(src), Some(src));
    w.units_mut().get_mut(src_id).unwrap().rts.mObjectKind.mValue = 0;
    w.units_mut().get_mut(src_id).unwrap().complex.mProjectileStart.x = 12.0;
    assert_eq!(UnitStep::new(&mut w, dst, false).begin_copy(src), Some(0));
    assert_eq!(w.units().get(id).unwrap().complex.mProjectileStart.x, 9.0);
}

#[test]
fn reset_keeps_the_old_model_until_release_and_finishes_only_on_the_same_generation() {
    use crate::units::{cu_small::ModelPlacement, step::UnitStep};
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    let old = crate::geom::model_handle::ModelHandle::from_raw(1 << 32 | 9);
    unit.physical_model.model = old;
    unit.physical_model.frame = 4;
    unit.physical_model.scale = 0.5;
    unit.physical_model.location.m[1][3] = -55.;
    let (key, handle) = world.units_mut().insert(unit, true);
    let reset =
        PendingModelRelease::begin(UnitStep::new(&mut world, handle, false), Default::default(), false).unwrap();
    assert_eq!(reset.previous, old);
    assert_eq!(world.units().get(key).unwrap().physical_model.model, old);
    assert!(matches!(reset.finish(&mut world, ModelPlacement::cleared(), 2), QueueCleanup::Done));
    let u = world.units().get(key).unwrap();
    assert!(u.physical_model.model.is_none());
    assert_eq!(u.physical_model.frame, 0);
    assert_eq!(u.physical_model.scale, 1.);
    assert_eq!(u.physical_model.location.m, ee_base::math::types::GeTransformation::default().m);
    assert_eq!(u.goal_queues().len(), 2);
    world.units_mut().remove(key);
    let (other, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    world.units_mut().get_mut(other).unwrap().physical_model.model = old;
    assert!(matches!(reset.finish(&mut world, ModelPlacement::cleared(), 2), QueueCleanup::Done));
    let next = world.units().get(other).unwrap();
    assert_eq!(next.physical_model.model, old);
    assert!(next.goal_queues().is_empty());
}

#[test]
fn copy_reads_each_owners_class_upgrade_and_resolves_links_again_after_media() {
    let mut world = crate::World::new();
    let key = crate::ids::ClassId::new(3);
    let mut class = crate::world::UnitClass::new();
    class.fields.mUnitType = 2;
    world.unit_classes_mut().insert(key, class);
    let mut insert = |slot: u8, upgrade: u64| {
        let mut owner = Box::new(crate::world::Player::new());
        owner.objects.upgrades = vec![0, 0, upgrade];
        let player = crate::ids::PlayerId::new(slot).unwrap();
        world.set_player(player, owner);
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.unit.mUnitClass = Some(key);
        unit.rts.mPlayer = Some(player);
        unit.complex.mCurrentResearch = i32::from(slot);
        unit.physical_model.location.m[0][3] = f32::from(slot);
        world.units_mut().insert(unit, true)
    };
    let (a, dst) = insert(1, 43);
    let (b, src) = insert(2, 89);
    world.units_mut().get_mut(b).unwrap().complex.mContainer = Some(a);
    let pair = [dst, src];
    {
        let mut records =
            CopyPair { destination: super::super::step::UnitStep::new(&mut world, pair[0], false), source: pair[1] };
        assert_eq!(records.upgrades(), [43, 89]);
        assert_ne!(records.read(Query::SameTileSize(src)), 0);
        records.transform();
        records.copy(CopyStep::State { same_size: true });
        records.restore_behavior();
        records.copy(CopyStep::WaypointsAndBuildQueue);
        assert_eq!(records.source(Query::Research), 2);
    }
    assert_eq!(world.units().get(a).unwrap().physical_model.location.m[0][3], 2.);
    world.units_mut().get_mut(b).unwrap().complex.mContainer = Some(b);
    let mut records =
        CopyPair { destination: super::super::step::UnitStep::new(&mut world, pair[0], false), source: pair[1] };
    records.copy(CopyStep::Container);
    assert_eq!(records.read(Query::Container) as u64, src);
    records.destination.world.units_mut().remove(b);
    assert_eq!(records.read(Query::Container), 0);
    assert_eq!(records.upgrades(), [43, 0]);
}

#[test]
fn free_parts_releases_model_before_verification_and_skips_a_reused_slot() {
    use crate::units::{cu_small::ModelPlacement, eu_more, step::UnitStep};
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    let old = crate::geom::model_handle::ModelHandle::from_raw(1 << 32 | 9);
    unit.physical_model.model = old;
    unit.complex.mTurretAngles.push(0.2);
    unit.rts.mIsValid = true;
    let (key, handle) = world.units_mut().insert(unit, true);
    let pending = PendingModelRelease::free_parts(UnitStep::new(&mut world, handle, false));
    assert_eq!(pending.previous, old);
    let u = world.units().get(key).unwrap();
    assert!(u.complex.mTurretAngles.is_empty());
    assert_eq!(u.physical_model.model, old);
    assert_eq!(
        pending.finish_free_node(UnitStep::new(&mut world, handle, false), ModelPlacement::cleared(), false),
        Err(key)
    );
    let u = world.units().get(key).unwrap();
    assert!(u.physical_model.model.is_none());
    assert!(!u.rts.mIsNodeFreed);
    eu_more::release_node(&mut world, handle, Some(key)).unwrap();
    assert!(world.units().get(key).unwrap().rts.mIsNodeFreed);

    let stale = PendingModelRelease::free_parts(UnitStep::new(&mut world, handle, false));
    world.units_mut().remove(key);
    let (other, next) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    world.units_mut().get_mut(other).unwrap().physical_model.model = old;
    assert!(!stale.finish_free_node(UnitStep::new(&mut world, next, false), ModelPlacement::cleared(), true).unwrap());
    let u = world.units().get(other).unwrap();
    assert_eq!(u.physical_model.model, old);
    assert!(!u.rts.mIsNodeFreed);
}

#[test]
fn copied_goals_recheck_queue_bounds_after_callbacks_and_retain_each_live_link() {
    use crate::units::{goals, step::UnitStep};
    let mut w = crate::World::new();
    let goal = w.goals_mut().alloc(GOAL_UNLOAD_TRANSPORT, false, 0).to_raw();
    let (owner, dst) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let (other, src) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    for id in [owner, other] {
        goals::resize_unit_goal_queues(w.units_mut().get_mut(id).unwrap(), 1);
    }
    let source = w.units_mut().get_mut(other).unwrap();
    source.owned_goal_queue_mut(0).unwrap().goals = vec![goal, 0];
    source.complex.mHomeBase = Some(other);
    source.complex.mContainer = Some(other);
    let holders = w.units().holders(other).unwrap();
    {
        let mut records = CopyPair { destination: UnitStep::new(&mut w, dst, false), source: src };
        assert!(records.shared_queue(0));
        assert_eq!(records.goal(0, 0), Some((goal, true)));
        assert_eq!(records.goal(0, 1), Some((0, false)));
        assert_eq!(records.goal(0, 2), None);
        records.copy(CopyStep::Production);
        assert_eq!(records.retain(Query::HomeBase), src);
        records.copy(CopyStep::Container);
        assert_eq!(records.retain(Query::Container), src);
    }
    assert_eq!(w.units().holders(other), Some(holders + 2));
    let _ = w.units_mut().get_mut(other).unwrap().pop_owned_goal_queue();
    let records = CopyPair { destination: UnitStep::new(&mut w, dst, false), source: src };
    assert!(!records.shared_queue(0));
    assert_eq!(records.goal(0, 0), None);
}

#[test]
fn reset_defers_held_units_until_the_last_queue_destructor() {
    let mut w = crate::World::new();
    let mut u = Box::new(crate::world::Unit::new(true));
    crate::units::goals::resize_unit_goal_queues(&mut u, 1);
    let (owner, _) = w.units_mut().insert(u, true);
    let (held, _) = w.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let u = w.units_mut().get_mut(owner).unwrap();
    u.complex.mHeldUnits = vec![Some(held)];
    let first = QueueCleanup::pop(u, 1).after_reset(&mut w, owner);
    let QueueCleanup::Excess(queue, 0) = first else { panic!("expected one queue") };
    drop(queue);
    let next = QueueCleanup::Done.after_reset(&mut w, owner);
    let QueueCleanup::Held(pending) = next else { panic!("expected the first held link") };
    assert_eq!(pending.owner, owner);
}

#[test]
fn random_heading_is_drawn_once_even_without_a_class() {
    use crate::units::cu_records::RecordQuery;
    let mut world = crate::World::new();
    let handle = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true).1;
    let mut expected = ee_base::random::URandom::new(23);
    world.shared.random.set_seed(expected.seed);
    assert!(ResetHeading { random: false }.resolve(&world, handle).2.is_none());
    let (has_class, has_stats, draw) = ResetHeading { random: true }.resolve(&world, handle);
    assert!(!has_class && !has_stats);
    assert_eq!(world.shared.random.seed(), expected.seed);
    assert_eq!(draw.unwrap().generate().to_bits(), expected.generate().to_bits());
    assert_eq!(world.shared.random.seed(), expected.seed);
}
