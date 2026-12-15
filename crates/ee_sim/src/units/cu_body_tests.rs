use super::*;
use crate::units::cu_records::{ClassField, Link, Query, Trace};
use std::collections::BTreeMap;

/// A recording host: each statement asked (op, a, b, c), its answer from `answers` keyed by (op, a) (0 else).
#[derive(Default)]
struct Mock {
    jit_count: usize,
    cancelled: Option<usize>,
    replanted: Vec<(u32, usize)>,
    log: Vec<(Trace, u64, i64, i64)>,
    answers: BTreeMap<(Trace, u64), i64>,
    /// answers that change with each ask of (op, a): popped front first
    sequences: BTreeMap<(Trace, u64), Vec<i64>>,
}

impl Mock {
    fn answer(mut self, op: Trace, a: u64, value: i64) -> Self {
        self.answers.insert((op, a), value);
        self
    }
    fn sequence(mut self, op: Trace, a: u64, values: &[i64]) -> Self {
        self.sequences.insert((op, a), values.to_vec());
        self
    }
    fn ops(&self) -> Vec<Trace> {
        self.log.iter().map(|e| e.0).collect()
    }
    fn count(&self, op: Trace) -> usize {
        self.log.iter().filter(|e| e.0 == op).count()
    }
}

impl CuHost for Mock {
    fn cancel_paths(&mut self, _unit: u64) {
        self.cancelled = Some(self.log.len());
    }
    fn post_jit(&mut self, _: ProductionNotice) {
        self.jit_count += 1;
    }

    fn snapshot_units(&mut self, tile: u64) -> Vec<u64> {
        assert_eq!(tile, 5);
        vec![100]
    }
    fn record(&mut self, op: Trace, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
        if op == Trace::Read(Query::UnitId) {
            assert_eq!(unit, 1 + self.count(op) as u64, "read the newly completed part");
        } else {
            assert_eq!(unit, op.subject(1));
        }
        self.log.push((op, a, b, c));
        if op == Trace::SoundParameters {
            f[0] = 0.25;
        }
        if op == Trace::PlayFrameSound {
            assert_eq!(f[0], 0.25);
        }
        if let Some(values) = self.sequences.get_mut(&(op, a)) {
            if !values.is_empty() {
                return values.remove(0);
            }
        }
        *self.answers.get(&(op, a)).unwrap_or(&0)
    }
}

impl crate::units::cu_cargo::CuCargoHost for Mock {
    fn find_placement(&mut self, _p: &crate::units::cu_cargo::Placement, _m: &mut [[f32; 4]; 4]) -> bool {
        unreachable!("no body here searches")
    }
}

#[test]
fn a_dead_unit_is_not_killed_again() {
    let mut h = Mock::default();
    kill(&mut h, 1, true, false, false);
    assert_eq!(h.ops(), [Trace::Read(Query::HitPoints)]);
}

#[test]
fn kill_releases_the_world_in_order() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HitPoints), 0, 10)
        .answer(Trace::Read(Query::UnitSet(0)), 0, 50)
        .answer(Trace::Read(Query::SetHasType(0)), 50, 1)
        .sequence(Trace::Read(Query::NumPlayers), 0, &[2, 2, 2])
        .answer(Trace::Read(Query::PlayerAt(0)), 0, 60)
        .answer(Trace::Read(Query::EnemyState(0)), 60, 1)
        .answer(Trace::SwapKind, 0, 0)
        .answer(Trace::Read(Query::Class(ClassField::Category)), 0, 0x19)
        .answer(Trace::AddDeadStatistic, 0, 3)
        .answer(Trace::Read(Query::LastAttacker), 0, 70)
        .sequence(Trace::Read(Query::Holder), 0, &[80, 80])
        .answer(Trace::Read(Query::Class(ClassField::AirTrafficType)), 0, 2)
        .answer(Trace::Read(Query::NextPart), 0, 90)
        .sequence(Trace::GoalQueueCount, 0, &[2, 2, 2]);
    kill(&mut h, 1, true, false, false);
    assert_eq!(h.count(Trace::UpdateFreeUnitPower), 2);
    assert!(h.log.contains(&(Trace::ResetStatistics, 0, 1, 0)));
    assert!(h.log.contains(&(Trace::LowerStatistics, 0, 3, 0)));
    assert!(h.log.contains(&(Trace::Dereference, 70, 0, 0)));
    assert!(h.log.contains(&(Trace::Dereference, 80, 0, 0)));
    assert!(h.log.contains(&(Trace::AtcRemoveCargo, 0, 2, 0)));
    assert!(h.log.contains(&(Trace::StartAction, 0, 6000, 0)));
    assert!(h.log.contains(&(Trace::KillPart, 90, 1, 0)));
    assert_eq!(h.count(Trace::ClearGoalQueue), 2);
    assert_eq!(h.count(Trace::CancelQueuedProduction), 1);
    assert_eq!(h.count(Trace::CreateDeathUnit), 0);
    // the order of the releases
    let ops = h.ops();
    let at = |op| ops.iter().position(|&o| o == op).unwrap();
    assert!(at(Trace::UnitTaken) < at(Trace::SwapKind));
    assert!(at(Trace::HolderRelease) < at(Trace::Link(Link::Holder)));
    assert_eq!(h.cancelled, Some(at(Trace::DropPath)));
    assert!(at(Trace::StartAction) < at(Trace::ActionChanged));
    assert_eq!(ops.last(), Some(&Trace::UnitKill));
    assert_eq!(h.log.last().unwrap().2, 1);
}

#[test]
fn death_spawn_and_remains_sample_the_camera_on_opposite_sides_of_the_callback() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HitPoints), 0, 10)
        .answer(Trace::Read(Query::Class(ClassField::HasDeathSpawn)), 0, 1)
        .answer(Trace::Read(Query::Class(ClassField::HasRemains)), 0, 1)
        .sequence(Trace::FreeCamera, 0, &[0, 1]);
    kill(&mut h, 1, true, false, false);
    let seen: Vec<_> = h
        .ops()
        .into_iter()
        .filter(|op| matches!(op, Trace::FreeCamera | Trace::CreateDeathUnit | Trace::CreateRemainsUnit))
        .collect();
    assert_eq!(seen, [Trace::FreeCamera, Trace::CreateDeathUnit, Trace::FreeCamera]);
}

#[test]
fn a_research_keeping_kill_suppresses_the_death_units_and_keeps_production() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HitPoints), 0, 10)
        .answer(Trace::Read(Query::Class(ClassField::HasDeathSpawn)), 0, 1)
        .answer(Trace::SwapKind, 0, 1);
    kill(&mut h, 1, false, true, false);
    assert_eq!(h.count(Trace::CreateDeathUnit), 0);
    assert_eq!(h.count(Trace::CancelQueuedProduction), 0);
    assert_eq!(h.count(Trace::AddDeadStatistic), 0);
    assert!(h.log.contains(&(Trace::StartAction, 0, 6003, 0)));
    assert!(h.log.contains(&(Trace::UnitTaken, 0, 1, 0)));
    assert_eq!(h.log.last().unwrap().2, 2);
}

#[test]
fn insurance_uses_the_live_power_set_and_unrounded_amount() {
    let mut world = crate::World::new();
    let mut db = [0u8; 184];
    db[0x68..0x6c].copy_from_slice(&1i32.to_le_bytes());
    db[0x8c..0x90].copy_from_slice(&(UNIT_TYPE_FARM as i32).to_le_bytes());
    crate::app::unit_sets::load_record_in(&mut world, &db);
    crate::app::unit_sets::link_in(&mut world);
    let id = crate::ids::ClassId::new(UNIT_TYPE_FARM as u16);
    let mut class = crate::world::UnitClass::new();
    class.fields.mUnitType = UNIT_TYPE_FARM as u32;
    world.unit_classes_mut().insert(id, class);
    let mut record = Box::new(crate::world::Unit::new(true));
    record.unit.mUnitClass = Some(id);
    record.complex.mIsBuilt = false;
    let (uid, unit) = world.units_mut().insert(record, true);
    let index = (Insurance::POWER - crate::tech::civ::POWER_FIRST) as usize;
    assert_eq!(Insurance.resolve(&world, unit), None);
    world.tech_mut().civ_mut().powers.resize(index + 1, Default::default());
    world.tech_mut().civ_mut().powers[index] =
        crate::tech::civ::EeTechCivPower { mID: Insurance::POWER, mUnitSet: 0, mAmount: 0.375, ..Default::default() };
    assert_eq!(Insurance.resolve(&world, unit), None);
    world.units_mut().get_mut(uid).unwrap().complex.mIsBuilt = true;
    assert_eq!(Insurance.resolve(&world, unit), Some(0.375));
    world.tech_mut().civ_mut().powers[index].mUnitSet = -1;
    assert_eq!(Insurance.resolve(&world, unit), None);
}

#[test]
fn the_insurance_pays_a_covered_unit() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::HitPoints), 0, 10)
        .answer(Trace::HasInsurance, 0, 1)
        .answer(Trace::GetInsurance, 0, 1)
        .answer(Trace::Read(Query::InUnitSet(0)), 0, 1)
        .answer(Trace::Read(Query::Class(ClassField::UnitType)), 0, 0x2a);
    kill(&mut h, 1, true, false, false);
    assert_eq!(h.count(Trace::PayInsurance), 0, "an unbuilt farm is not covered");
    let mut h = h.answer(Trace::Read(Query::Built), 0, 1);
    kill(&mut h, 1, true, false, false);
    // (the power record is the host's to fill: the mock leaves its amount 0)
    assert!(h.log.contains(&(Trace::PayInsurance, 0, bits(0.0), 0)));
}

#[test]
fn invalidate_releases_every_reference() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Research), 0, 5)
        .sequence(Trace::Read(Query::TargetCount), 0, &[2, 2, 2])
        .sequence(Trace::Read(Query::PatrolGroup), 0, &[7, 0])
        .answer(Trace::Read(Query::NextPart), 0, 9)
        .answer(Trace::IsLandBuilding, 0, 1);
    invalidate(&mut h, 1);
    assert!(h.log.contains(&(Trace::PlayEffect, 0, 100000, 0)));
    assert_eq!(h.count(Trace::BuildTargetDereference), 2);
    assert_eq!(h.count(Trace::PatrolRemove), 1);
    assert_eq!(h.count(Trace::PatrolDereference), 0);
    assert!(h.log.contains(&(Trace::Dereference, 9, 0, 0)));
    assert_eq!(h.count(Trace::Link(Link::NextPart)), 1);
    assert_eq!(h.count(Trace::Link(Link::Mine)), 0);
    assert_eq!(h.count(Trace::Link(Link::Owner)), 2);
    // the held units released by cu_world.rs (no held unit here: the list cleared)
    assert_eq!(h.count(Trace::SetClearHeld), 1);
    assert_eq!(h.count(Trace::UnloadButtons), 0, "an unbuilt building keeps its buttons");
    assert_eq!(h.ops().last(), Some(&Trace::SetFoundation));
}

#[test]
fn start_production_starts_the_first_available_entry() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Built), 0, 1)
        .answer(Trace::Read(Query::Technology(0)), 0, 300)
        .answer(Trace::ResearchNode, 0, 40)
        .answer(Trace::NodeAvailable, 40, 1)
        .answer(Trace::CanProduce, 0, 1)
        .answer(Trace::NodeMakesUnit, 40, 1)
        .answer(Trace::NodeUnitClass, 40, 12)
        .answer(Trace::Read(Query::LookupClass(0)), 0, 120)
        .answer(Trace::BuildTimeScale, 0, bits(1.5))
        .answer(Trace::NodeBuildTime, 40, 7);
    start_production(&mut h, 1);
    assert!(h.log.contains(&(Trace::PlayEffect, 0, 300, 0)));
    assert!(h.log.contains(&(Trace::SetProductionTime, 0, 10, 0)), "7 * 1.5 rounds to even");
    assert_eq!(h.jit_count, 0);
    assert_eq!(h.ops().last(), Some(&Trace::SetRemoveProduction));
    assert_eq!(h.count(Trace::Random), 0, "no draw for a class other than the citizen");
}

#[test]
fn start_production_refunds_unavailable_entries() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Built), 0, 1)
        .sequence(Trace::Read(Query::Technology(0)), 0, &[300, 301])
        .sequence(Trace::ResearchNode, 0, &[40, 41])
        .sequence(Trace::Read(Query::QueueEmpty), 0, &[0, 1, 1]);
    start_production(&mut h, 1);
    assert_eq!(h.count(Trace::RefundTechnology), 2);
    assert!(h.log.contains(&(Trace::RefundTechnology, 41, bits(1.0), 0)));
    assert_eq!(h.jit_count, 2);
}

#[test]
fn completed_granaries_replant_with_the_part_id() {
    let mut h = Mock::default()
        .answer(Trace::PartOwner, 1, 60)
        .answer(Trace::Peer(Query::Class(ClassField::UnitType)), 1, UNIT_TYPE_GRANARY)
        .answer(Trace::Read(Query::UnitId), 0, 0x8000_0001);
    set_built_with(&mut h, 1, true, true, |h, order| h.replanted.push((order.id, h.log.len())));
    let buttons = h.ops().iter().position(|&op| op == Trace::PartLoadButtons).unwrap();
    assert_eq!(h.replanted, [(0x8000_0001, buttons)]);
    assert_eq!(h.log[buttons - 1].0, Trace::Read(Query::UnitId));
}

#[test]
fn explicit_input_submits_each_completed_part_before_buttons_and_payment() {
    let mut h = Mock::default()
        .answer(Trace::Peer(Query::NextPart), 1, 2)
        .answer(Trace::PartOwner, 1, 60)
        .answer(Trace::PartOwner, 2, 60)
        .answer(Trace::Peer(Query::Class(ClassField::UnitType)), 1, UNIT_TYPE_GRANARY)
        .answer(Trace::Peer(Query::Class(ClassField::UnitType)), 2, UNIT_TYPE_GRANARY_IMPROVED)
        .sequence(Trace::Read(Query::UnitId), 0, &[444, 555]);
    let mut sent = Vec::new();
    set_built_with(&mut h, 1, true, true, |h, order| {
        sent.push((
            order.id,
            h.count(Trace::PartUnitCompleted),
            h.count(Trace::PartLoadButtons),
            h.count(Trace::SetPaid),
        ));
    });
    assert_eq!(sent, [(444, 1, 0, 0), (555, 2, 1, 1)]);
    assert!(h.replanted.is_empty());
}

#[test]
fn set_built_walks_the_parts() {
    let mut h = Mock::default().answer(Trace::PartOwner, 1, 60).answer(Trace::Peer(Query::NextPart), 1, 2).answer(
        Trace::Peer(Query::Class(ClassField::UnitType)),
        2,
        0x34,
    );
    set_built_with(&mut h, 1, true, true, |h, order| h.replanted.push((order.id, h.log.len())));
    assert!(h.log.contains(&(Trace::PartUnitCompleted, 1, 60, 0)));
    assert_eq!(h.replanted.len(), 0, "the second part has no player");
    assert_eq!(h.count(Trace::PartLoadButtons), 2);
    assert_eq!(h.count(Trace::SetPaid), 2);
    let mut h = Mock::default();
    clear_built_parts(&mut h, 1);
    assert_eq!(
        h.ops(),
        [Trace::PartOwner, Trace::SetBuilt, Trace::Peer(Query::NextPart)],
        "unbuilding stores the flag only"
    );
}

#[test]
fn a_dying_unit_refuses_other_actions() {
    let mut h = Mock::default().answer(Trace::Read(Query::HasCommand), 0, 1).answer(Trace::CommandType, 0, 6001);
    start_action(&mut h, 1, 2000);
    assert_eq!(h.count(Trace::SetCommand), 0);
    h = h.answer(Trace::SetCommand, 0, 73);
    start_action(&mut h, 1, 6005);
    assert_eq!(h.log.last(), Some(&(Trace::ApplyCommand, 73, 0, 0)));
    assert!(h.log.contains(&(Trace::SetCommand, 0, 6005, 0)));
    let mut h = h.answer(Trace::IsLandBuilding, 0, 1);
    start_action(&mut h, 1, 2000);
    assert!(h.log.contains(&(Trace::SetCommand, 0, 2000, 0)));
}

#[test]
fn set_animation_plays_the_frames_sound() {
    let mut h = Mock::default()
        .answer(Trace::Model, 0, 30)
        .answer(Trace::ModelStartFrame, 30, 4)
        .answer(Trace::ModelLastFrame, 30, 9)
        .answer(Trace::ModelFrame, 0, 4)
        .answer(Trace::ModelSound2Frame, 30, 4)
        .answer(Trace::ModelSound1Frame, 30, 3)
        .answer(Trace::ModelSound2, 30, 44);
    set_animation(&mut h, 1, 3, -1, false);
    assert!(h.log.contains(&(Trace::SetModelFrame, 0, 4, 0)));
    assert!(h.log.contains(&(Trace::SetNextFrame, 0, 5, 0)));
    assert!(h.log.contains(&(Trace::PlayFrameSound, 44, 0, 0)));
    // the same death animation again: nothing
    let mut h = Mock::default().answer(Trace::Read(Query::Animation), 0, 0xd);
    set_animation(&mut h, 1, 0xd, 2, false);
    assert_eq!(h.ops(), [Trace::Model, Trace::Read(Query::Animation)]);
}

#[test]
fn insurance_notices_pass_the_thresholds() {
    let mut h = Mock::default()
        .sequence(Trace::UnitPlayer, 0, &[60, 60])
        .answer(Trace::ClassTechNode, 60, 40)
        .answer(Trace::CurrentPlayerHandle, 0, 60)
        .sequence(Trace::InsuranceSound, 0, &[120, 0])
        // food 90 -> 150 (passes 100: shown 100), wood 0 -> 10 (under 20: shown as is), the rest unchanged
        .sequence(Trace::RefundTotal, 60, &[90, 0, 0, 0, 0, 90, 0, 0, 0, 0, 150, 10, 0, 0, 0]);
    pay_insurance(&mut h, 1, 0.5);
    // one notice each for food and wood (units round 22: the text is cu_small.rs insurance_text's)
    assert_eq!(h.count(Trace::SInsuranceChatLine), 2);
    let cues: Vec<_> = h
        .log
        .iter()
        .filter_map(|&(op, handle, _, _)| {
            matches!(op, Trace::SInsuranceChatLine | Trace::InsuranceSound | Trace::PlayAtVolume)
                .then_some((op, handle))
        })
        .collect();
    assert_eq!(
        cues,
        [
            (Trace::SInsuranceChatLine, 60),
            (Trace::InsuranceSound, 0),
            (Trace::PlayAtVolume, 120),
            (Trace::SInsuranceChatLine, 60),
            (Trace::InsuranceSound, 0)
        ]
    );
    assert!(h.log.contains(&(Trace::RefundTechnology, 40, bits(0.5), 0)));
    assert_eq!(h.count(Trace::DisbandEffect), 1);
}

#[test]
fn contacts_are_mutual_and_in_one_layer() {
    let mut h = Mock::default()
        .answer(Trace::ReadFloat(FloatField::InnerSphere), 0, bits(0.5))
        .answer(Trace::LocationX, 0, bits(10.5))
        .answer(Trace::LocationY, 0, bits(20.5))
        .answer(Trace::MapTile, 0, 5)
        .answer(Trace::ComplexUnit, 100, 7)
        .answer(Trace::Peer(Query::CollisionFlag), 7, 1)
        .answer(Trace::Peer(Query::HitPoints), 7, 5)
        .answer(Trace::Peer(Query::Class(ClassField::Handle)), 7, 70);
    find_contacts(&mut h, 1);
    // a radius of 0.5 covers tiles 10..=11 x 20..=21
    assert_eq!(h.count(Trace::MapTile), 4);
    assert!(h.log.contains(&(Trace::MapTile, 0, 10, 20)));
    assert!(h.log.contains(&(Trace::MapTile, 0, 11, 21)));
    assert!(h.log.contains(&(Trace::AddContact, 1, 7, 0)));
    assert!(h.log.contains(&(Trace::AddContact, 7, 1, 0)));
    // another layer: no contact
    let mut h = h.answer(Trace::FliesOver, 70, 1);
    h.log.clear();
    find_contacts(&mut h, 1);
    assert_eq!(h.count(Trace::AddContact), 0);
}

#[test]
fn floor_is_the_originals() {
    assert_eq!(floor(10.0), 10);
    assert_eq!(floor(10.5), 10);
    assert_eq!(floor(11.5), 11);
    assert_eq!(floor(-0.5), -1);
    assert_eq!(floor(-1.5), -2);
}

#[test]
fn animation_and_command_use_the_live_unit_and_preserve_repeated_swim() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mIsFoundation = true;
    unit.complex.mCommand = crate::ids::ActionHandle::from_u64(7);
    unit.complex.mSound = crate::ids::SoundInstanceHandle::from_raw(2);
    let (id, handle) = world.units_mut().insert(unit, true);
    UnitStep::new(&mut world, handle, false).install_command(5);
    assert!(world.units().get(id).unwrap().complex.mCommand.is_none());
    assert_eq!(UnitStep::new(&mut world, handle, false).switch_part(0xd, true), Some(true));
    assert_eq!(UnitStep::new(&mut world, handle, false).switch_part(0xd, false), None);
    assert!(world.units().get(id).unwrap().complex.mIsAnimationPaused);
    assert!(UnitStep::new(&mut world, handle, false).advance_animation(-1));
    assert_eq!(world.units().get(id).unwrap().complex.mNextFrame, -1);
    assert_eq!(UnitStep::new(&mut world, 0, false).switch_part(2, false), Some(false));
}

#[test]
fn area_templates_keep_their_owner_but_recheck_each_upgrade_slot() {
    let mut world = crate::World::new();
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.fields.mAreaEffectTemplates = [-1, 0, 2, 3];
    let key = world.register_upgrade(stats);
    assert!(AreaTemplate::read(&world, key, 0).is_none());
    assert!(AreaTemplate::read(&world, key, 1).is_none());
    let first = AreaTemplate::read(&world, key, 2).unwrap();
    world.upgrade_mut(key).unwrap().fields.mAreaEffectTemplates[3] = 9;
    let second = AreaTemplate::read(&world, key, 3).unwrap();
    assert_eq!((first.index, second.index), (2, 9));
    assert_eq!((first.variant, second.variant), (0, 0));
    assert!(std::sync::Arc::ptr_eq(&first.records, &world.shared.areas));
    assert!(std::sync::Arc::ptr_eq(&first.records, &second.records));
    world.remove_upgrade(key);
    assert!(AreaTemplate::read(&world, key, 3).is_none());
}

#[test]
fn citizen_choice_defers_the_draw_and_preserves_the_missing_class_fallback() {
    let mut world = crate::World::new();
    let mut expected = ee_base::random::URandom::new(17);
    world.shared.random.set_seed(expected.seed);
    let mut class = crate::world::UnitClass::new();
    class.fields.mUnitType = UNIT_TYPE_CITIZEN as u32;
    let id = crate::ids::ClassId::new(3);
    world.unit_classes_mut().insert(id, class);
    let mut unit = crate::world::Unit::new(true);
    unit.unit.mUnitClass = Some(id);
    let handle = world.units_mut().insert(Box::new(unit), true).1;
    assert!(CitizenChoice(4).resolve(&world, 0).is_none());
    let selected = CitizenChoice(3).resolve(&world, handle).unwrap();
    let fallback = CitizenChoice(4).resolve(&world, handle).unwrap();
    assert_eq!(world.shared.random.seed(), expected.seed);
    assert_eq!(selected.generate().to_bits(), expected.generate().to_bits());
    assert_eq!(fallback.generate().to_bits(), expected.generate().to_bits());
    assert_eq!(world.shared.random.seed(), expected.seed);
}
