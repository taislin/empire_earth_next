use super::*;

use crate::units::cu_records::{ClassField, Link, Query, Trace};
use std::collections::BTreeMap;

/// A recording host: each statement asked (op, a, b, c), its answer from `answers` keyed by (op, a) or
/// `sequences` (popped front first); the placement searches answer `placed`.
#[derive(Default)]
struct Mock {
    jit_at: Option<usize>,
    log: Vec<(Trace, u64, i64, i64)>,
    answers: BTreeMap<(Trace, u64), i64>,
    sequences: BTreeMap<(Trace, u64), Vec<i64>>,
    placements: Vec<Placement>,
    placed: bool,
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
    fn count(&self, op: Trace) -> usize {
        self.log.iter().filter(|e| e.0 == op).count()
    }
    fn ops(&self) -> Vec<Trace> {
        self.log.iter().map(|e| e.0).collect()
    }
}

impl CuHost for Mock {
    fn post_jit(&mut self, _: ProductionNotice) {
        self.jit_at = Some(self.log.len());
    }

    fn record(&mut self, op: Trace, unit: u64, a: u64, b: i64, c: i64, _f: &mut [f32; 4]) -> i64 {
        assert_eq!(unit, op.subject(1));
        self.log.push((op, a, b, c));
        if let Some(values) = self.sequences.get_mut(&(op, a)) {
            if !values.is_empty() {
                return values.remove(0);
            }
        }
        *self.answers.get(&(op, a)).unwrap_or(&0)
    }
}

impl CuCargoHost for Mock {
    fn find_placement(&mut self, p: &Placement, m: &mut [[f32; 4]; 4]) -> bool {
        assert_eq!(m[0][0], 1.0, "the search starts from the identity");
        self.placements.push(*p);
        self.placed
    }
}

#[test]
fn update_jit_releases_the_research_and_the_queue_from_the_back() {
    let mut h = Mock::default()
        .answer(Trace::CurrentNode, 0, 40)
        .sequence(Trace::Read(Query::QueueSize), 0, &[2, 1, 0])
        .sequence(Trace::Read(Query::BackTech), 0, &[301, 300])
        .answer(Trace::ResearchNode, 0, 41)
        .answer(Trace::NodeUnitClass, 41, 5)
        .answer(Trace::Read(Query::LookupClass(0)), 0, 50)
        .answer(Trace::Read(Query::SelectedClass(0, ClassField::AiKind)), 50, 0x1b)
        .sequence(Trace::Read(Query::HeroesInProduction), 0, &[2, 2, 1, 1]);
    update_jit(&mut h, 1);
    // the current research is a technology (class index 0): allowed again, the JIT list told
    assert!(h.log.contains(&(Trace::SetNodeAllowed, 40, 1, 0)));
    let heroes: Vec<i64> = h.log.iter().filter(|e| e.0 == Trace::HeroesInProduction).map(|e| e.2).collect();
    assert_eq!(heroes, [1, 0]);
    assert_eq!(h.count(Trace::RefundTechnology), 2);
    assert_eq!(h.count(Trace::SetPopQueue), 2);
    assert_eq!(h.jit_at, Some(h.log.len()));
}

#[test]
fn remove_research_keeps_the_rest_in_order() {
    let mut h = Mock::default()
        .sequence(Trace::Read(Query::QueueSize), 0, &[3, 3, 2, 1, 0])
        .sequence(Trace::Read(Query::Technology(0)), 0, &[5, 7, 5])
        .sequence(Trace::Read(Query::FrontFlag), 0, &[0, 1, 0]);
    remove_research(&mut h, 1, 5, 0);
    // the first 5 removed, the second kept (not remove-all)
    let pushed: Vec<(i64, i64)> =
        h.log.iter().filter(|e| e.0 == Trace::SetAppendProduction).map(|e| (e.2, e.3)).collect();
    assert_eq!(pushed, [(7, 1), (5, 0)]);
    assert_eq!(h.count(Trace::RefundTechnology), 1);
    assert_eq!(h.count(Trace::IsLandBuilding), 0, "a removed entry ends it");
}

#[test]
fn replace_research_renames_or_drops_from_the_back() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Research), 0, 5)
        .answer(Trace::Read(Query::QueueSize), 0, 3)
        .sequence(Trace::Read(Query::Technology(0)), 0, &[5, 6, 5]);
    replace_research(&mut h, 1, 5, 100000);
    assert!(h.log.contains(&(Trace::SetProductionTime, 0, 0, 0)));
    let erased: Vec<i64> = h.log.iter().filter(|e| e.0 == Trace::SetRemoveProduction).map(|e| e.2).collect();
    assert_eq!(erased, [2, 0]);
}

#[test]
fn queue_research_pays_and_counts_a_hero_within_the_limit() {
    let base = || {
        Mock::default()
            .answer(Trace::ResearchNode, 0, 40)
            .answer(Trace::CanAfford, 40, 1)
            .answer(Trace::NodeAllowed, 40, 1)
            .answer(Trace::NodeUnitClass, 40, 5)
            .answer(Trace::Read(Query::LookupClass(0)), 0, 50)
            .answer(Trace::Read(Query::SelectedClass(0, ClassField::AiKind)), 50, 0x1b)
            .answer(Trace::Read(Query::HeroLimit), 0, 2)
    };
    let mut scenario = base().answer(Trace::ScenarioGame, 0, 1);
    queue_research(&mut scenario, 1, 300, false);
    assert_eq!(scenario.count(Trace::Pay), 1);
    assert_eq!(scenario.count(Trace::Read(Query::HeroLimit)), 0);
    assert_eq!(scenario.count(Trace::HeroCount), 0);
    let mut h = base().answer(Trace::HeroCount, 0, 2);
    queue_research(&mut h, 1, 300, false);
    assert_eq!(h.count(Trace::Pay), 0, "the hero limit is reached");
    let mut h = base().answer(Trace::HeroCount, 0, 1).answer(Trace::Read(Query::JitManufacturing), 0, 1);
    queue_research(&mut h, 1, 300, true);
    assert!(h.log.contains(&(Trace::SetPrependProduction, 0, 300, 1)));
    assert!(h.log.contains(&(Trace::HeroesInProduction, 0, 1, 0)));
    assert_eq!(h.count(Trace::Pay), 1);
    assert_eq!(h.count(Trace::SetNodeAllowed), 0, "a unit stays allowed");
}

#[test]
fn load_cargo_takes_a_living_unit_that_fits() {
    let mut h = Mock::default().answer(Trace::Peer(Query::Class(ClassField::Weight)), 9, 3).answer(
        Trace::Read(Query::CargoRoom),
        0,
        2,
    );
    assert_eq!(load_cargo(&mut h, 1, 9, false, false), 7);
    let mut h = Mock::default()
        .answer(Trace::Peer(Query::Class(ClassField::Weight)), 9, 3)
        .answer(Trace::Read(Query::CargoRoom), 0, 5)
        .answer(Trace::Peer(Query::HitPoints), 9, 10)
        .answer(Trace::OffMapInfo, 9, 70)
        .answer(Trace::IsTransport, 0, 1)
        .answer(Trace::Read(Query::Class(ClassField::UnitType)), 0, 0x2a0);
    assert_eq!(load_cargo(&mut h, 1, 9, false, true), 0);
    assert!(h.log.contains(&(Trace::SetCargoRoom, 0, 2, 0)));
    assert!(h.log.contains(&(Trace::SetOffMapReason, 70, 6, 0)), "a fortress' reason");
    assert!(h.log.contains(&(Trace::CargoAdded, 9, 1, 0)));
    assert_eq!(h.count(Trace::ReferenceUnit), 1);
}

#[test]
fn garrison_and_kill_cargo_count_the_dead() {
    let mut h = Mock::default()
        .answer(Trace::Peer(Query::Class(ClassField::Weight)), 9, 1)
        .answer(Trace::Read(Query::Class(ClassField::GarrisonCapacity)), 0, 4)
        .answer(Trace::UnitDeadStatistic, 9, 2);
    assert!(garrison_unit(&mut h, 1, 9));
    assert!(h.log.contains(&(Trace::LowerStatistics, 0, 2, 0)));
    let mut h = Mock::default()
        .sequence(Trace::Read(Query::CargoCount), 0, &[1, 1, 0])
        .answer(Trace::Read(Query::Cargo(0)), 0, 9)
        .answer(Trace::Peer(Query::Class(ClassField::Category)), 9, 2);
    kill_cargo(&mut h, 1);
    assert!(h.log.contains(&(Trace::KillUnit, 9, 0, 0)));
    assert!(h.log.contains(&(Trace::UnitStatsReset, 9, 1, 0)));
}

#[test]
fn release_and_replace_cargo() {
    let mut h = Mock::default().answer(Trace::Read(Query::CargoCount), 0, 2).sequence(
        Trace::Read(Query::Cargo(0)),
        0,
        &[8, 9, 9],
    );
    release_cargo(&mut h, 1, 9);
    assert!(h.log.contains(&(Trace::UnloadCargo, 9, 0, 0)));
    assert_eq!(h.ops().last(), Some(&Trace::PeerLink(Link::Container)));
    let mut h = Mock::default()
        .answer(Trace::Read(Query::CargoCount), 0, 1)
        .answer(Trace::Read(Query::Cargo(0)), 0, 8)
        .answer(Trace::Peer(Query::Class(ClassField::Weight)), 8, 2)
        .answer(Trace::Peer(Query::Class(ClassField::Weight)), 7, 5);
    replace_cargo(&mut h, 1, 8, 7);
    assert!(h.log.contains(&(Trace::Link(Link::CargoAt(0)), 7, 0, 0)));
    let rooms: Vec<i64> = h.log.iter().filter(|e| e.0 == Trace::SetCargoRoom).map(|e| e.2).collect();
    assert_eq!(rooms, [2, -3, 0]);
}

#[test]
fn unloading_at_a_tile_searches_each_cargo_from_the_back() {
    let mut h = Mock { placed: true, ..Default::default() }
        .answer(Trace::Read(Query::CargoCount), 0, 2)
        .answer(Trace::Read(Query::Cargo(0)), 0, 9)
        .answer(Trace::Peer(Query::HitPoints), 9, 3)
        .answer(Trace::ReadFloat(FloatField::Range), 0, i64::from(2.5f32.to_bits()));
    unload_cargo_at_tile(&mut h, 1, 10, 11, true);
    assert_eq!(h.placements.len(), 2);
    assert_eq!(h.placements[0].rings, 2, "2.5 rounds to even");
    assert!(h.placements[0].corners && h.placements[0].include_center);
    let unloaded: Vec<i64> = h.log.iter().filter(|e| e.0 == Trace::UnloadCargoAt).map(|e| e.2).collect();
    assert_eq!(unloaded, [1, 0]);
    assert!(h.log.contains(&(Trace::AddEvent, 0, -1, 0)), "still aboard: the event");
}

#[test]
fn unloading_now_needs_the_cargo_aboard() {
    let mut h = Mock::default().answer(Trace::Read(Query::CargoCount), 0, 1).answer(Trace::Read(Query::Cargo(0)), 0, 8);
    assert!(!unload_cargo_now(&mut h, 1, 9));
    let mut h = Mock::default().answer(Trace::Read(Query::CargoCount), 0, 1).answer(Trace::Read(Query::Cargo(0)), 0, 9);
    assert!(unload_cargo_now(&mut h, 1, 9), "a dead cargo is released");
    assert!(h.log.contains(&(Trace::ReleaseCargo, 9, 0, 0)));
}

#[test]
fn unload_cargo_at_answers_a_still_referenced_cargo() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Cargo(0)), 0, 9)
        .answer(Trace::Peer(Query::HitPoints), 9, 3)
        .answer(Trace::Peer(Query::TileX), 9, 4)
        .answer(Trace::UnloadCargo, 9, 1);
    let m = [[0.0f32; 4]; 4];
    assert_eq!(unload_cargo_at(&mut h, 1, 0, &m), 9);
    assert!(h.log.contains(&(Trace::ActivateUnit, 9, 0, 0)));
    assert!(h.log.contains(&(Trace::UnitStartAction, 9, 5000, 0)));
    assert_eq!(h.count(Trace::PeerLink(Link::Container)), 1);
}

#[test]
fn aircraft_unload_assigns_the_queried_planet_before_activation() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Cargo(0)), 0, 9)
        .answer(Trace::Peer(Query::HitPoints), 9, 3)
        .answer(Trace::Peer(Query::Class(ClassField::Domains)), 9, MOVEMENT_AIR)
        .answer(Trace::LandContinent, 9, 0x1_0007);
    unload_cargo_at(&mut h, 1, 0, &identity());
    let trace = h
        .log
        .iter()
        .copied()
        .filter(|e| matches!(e.0, Trace::LandContinent | Trace::UnitSetPlanet | Trace::ActivateUnit))
        .collect::<Vec<_>>();
    assert_eq!(
        trace,
        [(Trace::LandContinent, 9, 0, 0), (Trace::UnitSetPlanet, 9, 7, 0), (Trace::ActivateUnit, 9, 0, 0)]
    );
}

#[test]
fn order_repair_puts_the_target_first() {
    let mut h = Mock::default().answer(Trace::GoalIsBuild, 0, 1).answer(Trace::BuildGoalTarget, 0, 79);
    order_repair(&mut h, 1, 9);
    assert!(h.log.contains(&(Trace::ReferenceOther, 79, 0, 0)));
    let ops = h.ops();
    assert!(
        ops.iter().position(|&step| step == Trace::ReferenceOther).unwrap()
            < ops.iter().position(|&step| step == Trace::DropFinishedGoals).unwrap()
    );
    let mut h = Mock::default().answer(Trace::Read(Query::BuildQueueIndex(0)), 9, 2);
    order_repair(&mut h, 1, 9);
    assert!(h.log.contains(&(Trace::SetRemoveTarget, 0, 2, 0)));
    assert_eq!(h.count(Trace::ReferenceOther), 0, "a queued target is referenced already");
    assert_eq!(h.ops().last(), Some(&Trace::SetClearShiftQueued));
    let mut h = Mock::default().answer(Trace::Read(Query::BuildQueueIndex(0)), 9, -1).answer(
        Trace::Read(Query::ContactMissing(0)),
        9,
        1,
    );
    add_build_target(&mut h, 1, 9);
    add_contact(&mut h, 1, 9);
    assert_eq!(h.count(Trace::ReferenceOther), 2);
}

#[test]
fn unload_uses_the_last_matching_passenger_and_rechecks_live_links() {
    use crate::units::cu_records::RecordQuery;
    let mut world = crate::World::new();
    let class = crate::ids::ClassId::new(1);
    let mut item = crate::world::UnitClass::new();
    item.fields.mCategory = crate::unit_ids::EEUnitCategory::kUnitCategoryLandTransport as u32;
    let transport = world.unit_classes_mut().insert(class, item);
    let (id, passenger) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    world.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(id);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.unit.mUnitClass = Some(class);
    unit.complex.mCargo = vec![Some(id), None, Some(id)];
    let (_, carrier) = world.units_mut().insert(unit, true);
    assert_eq!(CargoIndex::First(passenger).resolve(&world, carrier), Some(0));
    assert_eq!(CargoIndex::Last(passenger).resolve(&world, carrier), Some(2));
    let found = UnloadSlot::LastMatch(passenger).resolve(&world, carrier).unwrap();
    assert_eq!(found.index, 2);
    assert_eq!(found.check, Some(RoomCheck { class: transport, complex: passenger }));
    world.units_mut().remove(id).unwrap();
    assert!(UnloadSlot::LastMatch(passenger).resolve(&world, carrier).is_none());
    let slot = UnloadSlot::At(0).resolve(&world, carrier).unwrap();
    assert_eq!(slot.cargo, 0);
    assert_eq!(slot.check.unwrap().complex, 0);
}

#[test]
fn production_tail_reads_the_current_entry_and_handles_a_retired_unit() {
    use crate::units::cu_records::{production_entry, RecordQuery};
    let mut world = crate::World::new();
    let mut u = Box::new(crate::world::Unit::new(true));
    u.complex.mBuildQueue.push(production_entry(-77, 0));
    let (_, handle) = world.units_mut().insert(u, false);
    assert!(matches!(QueueTail { changed: true }.resolve(&world, handle), Tail::Technology(-77)));
    Change::Field(Field::PopQueue).apply(&mut world, handle);
    assert!(matches!(QueueTail { changed: true }.resolve(&world, handle), Tail::Empty(Some(_))));
    world.shared.begin_shutdown();
    assert!(matches!(QueueTail { changed: true }.resolve(&world, handle), Tail::Empty(None)));
    assert!(matches!(QueueTail { changed: true }.resolve(&world, 0), Tail::Empty(_)));
}

#[test]
fn queued_orders_are_refetched_after_refund_and_restored_in_order() {
    use super::super::step::UnitStep;
    use crate::units::cu_records::production_entry;
    let mut world = crate::World::new();
    let (id, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    assert_eq!(UnitStep::new(&mut world, unit, false).take_order(), None);
    UnitStep::new(&mut world, unit, false).restore_orders(vec![(-5, -1), (7, 0), (7, 3), (-5, 0)]);
    assert_eq!(UnitStep::new(&mut world, unit, false).take_order(), Some((-5, 1)));
    world.units_mut().get_mut(id).unwrap().complex.mBuildQueue.insert(0, production_entry(13, 0));
    assert_eq!(UnitStep::new(&mut world, unit, false).take_order(), Some((13, 0)));
    UnitStep::new(&mut world, unit, false).replace_orders(7, -8);
    assert_eq!(UnitStep::new(&mut world, unit, false).take_order(), Some((-8, 0)));
    UnitStep::new(&mut world, unit, false).replace_orders(-8, TECH_NONE as i32);
    assert_eq!(UnitStep::new(&mut world, unit, false).take_order(), Some((-5, 0)));
    assert_eq!(UnitStep::new(&mut world, unit, false).take_order(), None);
}

#[test]
fn a_hero_slot_tracks_only_the_current_owner_and_a_live_hero_class() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let player = crate::ids::PlayerId::new(2).unwrap();
    let mut owner = Box::new(crate::world::Player::new());
    owner.rts.mPlayerID = 2;
    world.set_player(player, owner);
    let mut source = Box::new(crate::world::Unit::new(true));
    source.rts.mPlayer = Some(player);
    let (_, handle) = world.units_mut().insert(source, true);
    let mut class = crate::world::UnitClass::new();
    class.fields.mAIKind = AI_KIND_HERO as u32;
    world.unit_classes_mut().insert(crate::ids::ClassId::new(3), class);
    let mut change = |op: HeroSlot, index| {
        op.apply_in(UnitStep::new(&mut world, handle, false), HeroClass(index));
        world.player(player).unwrap().fields.mNumHeroesInProduction
    };
    assert_eq!(change(HeroSlot::Reserve, 65539), 0);
    assert_eq!(change(HeroSlot::Reserve, 3), 1);
    assert_eq!(change(HeroSlot::Release, 4), 1);
    assert_eq!(change(HeroSlot::Release, 3), 0);
    assert_eq!(change(HeroSlot::Release, 3), 0);
    assert_eq!(HeroSlot::Reserve.next(i32::MAX), Some(i32::MIN));
}

#[test]
fn queue_filter_leaves_the_suffix_visible_at_each_refund() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let (id, unit) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let mut kept = Vec::new();
    UnitStep::new(&mut world, unit, false).restore_orders(vec![(11, 1), (0x432, 0), (12, 0), (0x5ab, 1)]);
    assert_eq!(UnitStep::new(&mut world, unit, false).remove_until(0x5ab, true, &mut kept), Some(0x432));
    assert_eq!(world.units().get(id).unwrap().complex.mBuildQueue.len(), 2);
    assert_eq!(kept, [(11, 1)]);
    assert_eq!(UnitStep::new(&mut world, unit, false).remove_until(0x5ab, false, &mut kept), None);
    assert_eq!(kept, [(11, 1), (12, 0), (0x5ab, 1)]);
}

#[test]
fn admission_uses_the_borrowed_cargo_and_host_records() {
    use crate::units::step::UnitStep;
    let mut world = crate::World::new();
    let class = crate::ids::ClassId::new(3);
    let mut fields = crate::world::UnitClass::new();
    fields.fields.mGarrisonCapacity = 5;
    fields.fields.mWeight = 3;
    world.unit_classes_mut().insert(class, fields);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.unit.mUnitClass = Some(class);
    unit.complex.mCargoRoom = 1;
    let (id, handle) = world.units_mut().insert(unit, true);
    let mut passenger = Box::new(crate::world::Unit::new(true));
    passenger.unit.mUnitClass = Some(class);
    let (passenger, cargo) = world.units_mut().insert(passenger, true);
    let mut step = UnitStep::new(&mut world, handle, false);
    step.world.units_mut().get_mut(passenger).unwrap().unit.mHitPoints = 0;
    assert!(!(Admission::Load { cargo, ignore_room: true }).update(&mut step));
    step.world.units_mut().get_mut(passenger).unwrap().unit.mHitPoints = 1;
    assert!(!(Admission::Load { cargo, ignore_room: false }).update(&mut step));
    assert!((Admission::Load { cargo, ignore_room: true }).update(&mut step));
    assert!(Admission::Garrison(cargo).update(&mut step));
    assert!(!Admission::Garrison(cargo).update(&mut step));
    let cx = &step.world.units().get(id).unwrap().complex;
    assert_eq!(cx.mCargoRoom, -2);
    assert_eq!(cx.mCargo, [Some(passenger)]);
    assert_eq!((cx.mGarrisonCount, cx.mGarrisonPopulation), (3, 3));
    assert!((Admission::Adjust { amount: -5, population: 17 }).update(&mut step));
    let cx = &step.world.units().get(id).unwrap().complex;
    assert_eq!((cx.mGarrisonCount, cx.mGarrisonPopulation), (0, 17));
}
